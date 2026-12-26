// SPDX-License-Identifier: GPL-2.0 OR BSD-3-Clause
// Copyright(c) 2023  Realtek Corporation
//! RTL8922AE PCIe steps, from `pci_be.c`: what
//! `rtw89_pci_ops_mac_pre_init_be` does before and after the rings are
//! programmed, `rtw89_pci_ops_mac_post_init_be` with `rtw89_pci_ltr_set_v2`,
//! `rtw89_pci_ops_mac_pre_deinit_be` and `rtw89_pci_disable_eq_be`. The rings
//! themselves are [`super::super::ax::pci::Rings`], which every rtw89 chip
//! shares. RTL8922D branches are not ported.
use super::power::bits;
use super::regs::*;
use super::{CHIP_CAV, CHIP_CBV};
use crate::wifi::realtek::ax::io::{
    AxError, AxIo, clear16, clear32, field16, field32, poll32, poll32_atomic, set16, set32,
};

/// `rtw8922a_pci_info` modes (`pci.h` enums): `MAC_AX_TX_BURST_V1_256B`,
/// `MAC_AX_RX_BURST_V1_128B`, `MAC_AX_TAG_NUM_8` and
/// `MAC_AX_WD_DMA_INTVL_256NS`.
const TX_BURST: u32 = 2;
const RX_BURST: u32 = 1;
const TAG_NUM: u32 = 7;
const WD_INTERVAL: u32 = 1;
/// `PCIE_RXBD_NORM`.
const RXBD_NORMAL: u32 = 0;
/// `rtw8922a_pci_info.mit_addr`.
pub const RX_MITIGATION: u32 = R_BE_PCIE_MIT_CH_EN;
/// CH0-CH11, which `rtw89_pci_ctrl_txdma_ch_be` stops and starts.
const DATA_CHANNELS: u32 = B_BE_TX_STOP1_MASK & !B_BE_STOP_CH12;
/// `min(U8_MAX, RTW89_PCI_RXBD_NUM_MAX / 2)`.
const MIT_COUNT: u32 = 128;

/// What `rtw89_pci_ctrl_trxdma_pcie_be` does to one of its three switches.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Switch {
    On,
    Off,
    Keep,
}

fn trx_dma<I: AxIo + ?Sized>(io: &mut I, trx: Switch, master: Switch) -> Result<(), AxError> {
    let mut value = io.read32(R_BE_HAXI_INIT_CFG1)?;
    match trx {
        Switch::On => value |= B_BE_TXDMA_EN | B_BE_RXDMA_EN,
        Switch::Off => value &= !(B_BE_TXDMA_EN | B_BE_RXDMA_EN),
        Switch::Keep => {}
    }
    match master {
        Switch::On => value &= !B_BE_STOP_AXI_MST,
        Switch::Off => value |= B_BE_STOP_AXI_MST,
        Switch::Keep => {}
    }
    io.write32(R_BE_HAXI_INIT_CFG1, value)?;
    if master == Switch::On {
        field32(
            io,
            R_BE_HAXI_MST_WDT_TIMEOUT_SEL_V1,
            B_BE_HAXI_MST_WDT_TIMEOUT_SEL_MASK,
            4,
        )?;
    }
    Ok(())
}

/// `rtw89_pci_clr_idx_all_be`, for RX rings of `rx_entries`.
fn clear_indices<I: AxIo + ?Sized>(io: &mut I, rx_entries: u16) -> Result<(), AxError> {
    io.write32(R_BE_TXBD_RWPTR_CLR1, B_BE_CLR_ALL_IDX_MASK)?;
    io.write32(
        R_BE_RXBD_RWPTR_CLR1_V1,
        B_BE_CLR_RXQ0_IDX | B_BE_CLR_RPQ0_IDX,
    )?;
    io.write16(R_BE_RXQ0_RXBD_IDX_V1, rx_entries - 1)?;
    io.write16(R_BE_RPQ0_RXBD_IDX_V1, rx_entries - 1)
}

/// `rtw89_pci_ctrl_txdma_ch_be`, then `_fw_ch_be(true)`.
fn channels<I: AxIo + ?Sized>(io: &mut I, data: bool) -> Result<(), AxError> {
    let mut stop = io.read32(R_BE_HAXI_DMA_STOP1)? | B_BE_STOP_CH13 | B_BE_STOP_CH14;
    if data {
        stop &= !DATA_CHANNELS;
    } else {
        stop |= DATA_CHANNELS;
    }
    io.write32(R_BE_HAXI_DMA_STOP1, stop)?;
    clear32(io, R_BE_HAXI_DMA_STOP1, B_BE_STOP_CH12)
}

/// `rtw89_pci_ops_mac_pre_init_be` up to `rtw89_pci_ops_reset`: the bus
/// watchdogs, DMA stopped and drained, every index cleared and the DMA mode.
pub fn before_rings<I: AxIo + ?Sized>(io: &mut I, rx_entries: u16) -> Result<(), AxError> {
    // rtw89_pci_set_io_rcy_be with MAC_AX_IO_RCY_ANA_TMR_DEF.
    for (timers, value) in [
        (
            &[
                R_BE_AON_WDT_TMR,
                R_BE_MDIO_WDT_TMR,
                R_BE_LA_MODE_WDT_TMR,
                R_BE_WDT_AR_TMR,
                R_BE_WDT_AW_TMR,
                R_BE_WDT_W_TMR,
                R_BE_WDT_B_TMR,
                R_BE_WDT_R_TMR,
            ][..],
            0x800,
        ),
        (&[R_BE_WLAN_WDT_TMR, R_BE_AXIDMA_WDT_TMR][..], 0x2_7100),
        (&[R_BE_LOCAL_WDT_TMR][..], 0x1_E848),
    ] {
        for &timer in timers {
            io.write32(timer, value)?;
        }
    }
    set32(io, R_BE_HCI_OPT_CTRL, BIT_WAKE_CTRL_V1)?;
    set32(io, R_BE_HAXI_DMA_STOP1, B_BE_STOP_WPDMA)?;
    trx_dma(io, Switch::Off, Switch::Off)?;
    clear_indices(io, rx_entries)?;
    for mask in [DMA_BUSY1_CHECK_BE, B_BE_RXQ0_BUSY_V1 | B_BE_RPQ0_BUSY_V1] {
        poll32(io, R_BE_HAXI_DMA_BUSY1, mask, 0, 10, 1_000)?;
    }
    // rtw89_pci_mode_op_be; the append mode is written back as it reads.
    let mut init = io.read32(R_BE_HAXI_INIT_CFG1)?;
    let append = io.read32(R_BE_RX_APPEND_MODE)?;
    let tags = io.read32(R_BE_HAXI_EXP_CTRL_V1)?;
    for (mask, value) in [
        (B_BE_RXQ_RXBD_MODE_MASK, RXBD_NORMAL),
        (B_BE_MAX_TXDMA_MASK, TX_BURST),
        (B_BE_MAX_RXDMA_MASK, RX_BURST),
        (B_BE_CFG_WD_PERIOD_IDLE_MASK, WD_INTERVAL),
        (B_BE_CFG_WD_PERIOD_ACTIVE_MASK, WD_INTERVAL),
    ] {
        init = init & !mask | bits(mask, value);
    }
    io.write32(R_BE_HAXI_INIT_CFG1, init)?;
    io.write32(R_BE_RX_APPEND_MODE, append)?;
    io.write32(
        R_BE_HAXI_EXP_CTRL_V1,
        tags & !B_BE_MAX_TAG_NUM_MASK | bits(B_BE_MAX_TAG_NUM_MASK, TAG_NUM),
    )
}

/// `rtw89_pci_ser_setting_be` for the 8922A.
fn error_recovery<I: AxIo + ?Sized>(io: &mut I, cut: u8) -> Result<(), AxError> {
    io.write32(R_BE_PL1_DBG_INFO, 0)?;
    clear32(io, R_BE_SER_PL1_CTRL, B_BE_PL1_SER_PL1_EN)?;
    let watched = B_BE_SER_PMU_IMR
        | B_BE_SER_PM_MASTER_IMR
        | B_BE_SER_LTSSM_IMR
        | B_BE_SER_PM_CLK_MASK
        | B_BE_SER_PCLKREQ_ACK_MASK;
    if cut <= CHIP_CBV {
        field32(
            io,
            R_BE_SER_PL1_CTRL,
            B_BE_PL1_TIMER_UNIT_MASK,
            PCIE_SER_TIMER_UNIT,
        )?;
        return clear32(io, R_BE_REG_PL1_MASK, watched | B_BE_SER_L1SUB_IMR);
    }
    // Linux only warns when the status does not clear.
    match poll32_atomic(io, R_BE_REG_PL1_ISR, u32::MAX, 0, 1, 1_000) {
        Ok(()) | Err(AxError::Timeout { .. }) => {}
        Err(error) => return Err(error),
    }
    field32(
        io,
        R_BE_SER_PL1_CTRL,
        B_BE_PL1_TIMER_UNIT_MASK,
        PCIE_SER_TIMER_UNIT,
    )?;
    set32(io, R_BE_SER_PL1_CTRL, B_BE_PL1_SER_PL1_EN)?;
    let mask = io.read32(R_BE_REG_PL1_MASK)?;
    io.write32(R_BE_REG_PL1_MASK, (mask | watched) & !B_BE_SER_L1SUB_IMR)
}

/// The rest of `rtw89_pci_ops_mac_pre_init_be`: the BD RAM reset, the PCIe
/// settings for chip cut `cut`, then DMA started with only CH12 enabled.
pub fn after_rings<I: AxIo + ?Sized>(io: &mut I, cut: u8) -> Result<(), AxError> {
    set32(io, R_BE_HAXI_INIT_CFG1, B_BE_SET_BDRAM_BOUND)?;
    poll32(
        io,
        R_BE_HAXI_INIT_CFG1,
        B_BE_SET_BDRAM_BOUND,
        0,
        50,
        500_000,
    )?;
    // rtw89_pci_debounce_be.
    let gated = io.read32(R_BE_SYS_PAGE_CLK_GATED)?;
    io.write32(
        R_BE_SYS_PAGE_CLK_GATED,
        gated & !B_BE_PCIE_PRST_DEBUNC_PERIOD_MASK | B_BE_SYM_PRST_DEBUNC_SEL,
    )?;
    // rtw89_pci_ldo_low_pwr_be.
    set32(io, R_BE_SYS_PW_CTRL, B_BE_PSUS_OFF_CAPC_EN)?;
    set32(
        io,
        R_BE_SYS_PAGE_CLK_GATED,
        B_BE_SOP_OFFPOOBS_PC | B_BE_CPHY_AUXCLK_OP | B_BE_CPHY_POWER_READY_CHK,
    )?;
    clear32(
        io,
        R_BE_SYS_SDIO_CTRL,
        B_BE_PCIE_FORCE_IBX_EN | B_BE_PCIE_DIS_L2_RTK_PERST | B_BE_PCIE_DIS_L2__CTRL_LDO_HCI,
    )?;
    clear32(io, R_BE_L1_2_CTRL_HCILDO, B_BE_PCIE_DIS_L1_2_CTRL_HCILDO)?;
    // rtw89_pci_pcie_setting_be.
    set32(io, R_BE_PCIE_FRZ_CLK, B_BE_PCIE_EN_AUX_CLK)?;
    clear32(io, R_BE_PCIE_PS_CTRL, B_BE_CMAC_EXIT_L1_EN)?;
    if cut != CHIP_CAV {
        set32(io, R_BE_EFUSE_CTRL_2_V1, B_BE_R_SYM_AUTOLOAD_WITH_PMC_SEL)?;
        set32(io, R_BE_PCIE_LAT_CTRL, B_BE_SYM_AUX_CLK_SEL)?;
    }
    error_recovery(io, cut)?;
    channels(io, false)?;
    trx_dma(io, Switch::On, Switch::On)
}

/// `rtw89_pci_ltr_set_v2`.
fn latency_tolerance<I: AxIo + ?Sized>(io: &mut I, on: bool) -> Result<(), AxError> {
    let mut values = [0; 7];
    for (value, reg) in values.iter_mut().zip([
        R_BE_LTR_CTRL_0,
        R_BE_LTR_CFG_0,
        R_BE_LTR_CFG_1,
        R_BE_LTR_DECISION_CTRL_V1,
        R_BE_LTR_LATENCY_IDX3_V1,
        R_BE_LTR_LATENCY_IDX1_V1,
        R_BE_LTR_LATENCY_IDX0_V1,
    ]) {
        *value = io.read32(reg)?;
        // rtw89_pci_ltr_is_err_reg_val.
        if matches!(*value, u32::MAX | 0xEAEA_EAEA) {
            return Err(AxError::Mac("LTR register reads an error value"));
        }
    }
    let [mut control, mut first, mut second, mut decision, ..] = values;
    let enables = B_BE_ENABLE_LTR_CTL_DECISION | B_BE_LTR_HW_DEC_EN_V1;
    if on {
        decision |= enables;
        control |= B_BE_LTR_HW_EN;
    } else {
        decision &= !(enables | B_BE_LTR_EN_PORT_V1_MASK);
        control &= !B_BE_LTR_HW_EN;
    }
    for (word, mask, value) in [
        (
            &mut decision,
            B_BE_LTR_SPACE_IDX_MASK | B_BE_LTR_IDX_DISABLE_V1_MASK,
            bits(B_BE_LTR_SPACE_IDX_MASK, PCI_LTR_SPC_500US),
        ),
        (
            &mut first,
            B_BE_LTR_IDLE_TIMER_IDX_MASK | B_BE_LTR_IDX_ACTIVE_MASK | B_BE_LTR_IDX_IDLE_MASK,
            bits(B_BE_LTR_IDLE_TIMER_IDX_MASK, PCI_LTR_IDLE_TIMER_3_2MS)
                | bits(B_BE_LTR_IDX_ACTIVE_MASK, 1)
                | bits(B_BE_LTR_IDX_IDLE_MASK, 3),
        ),
        (
            &mut second,
            B_BE_LTR_CMAC0_RX_USE_PG_TH_MASK | B_BE_LTR_CMAC1_RX_USE_PG_TH_MASK,
            bits(B_BE_LTR_CMAC0_RX_USE_PG_TH_MASK, 0xC0)
                | bits(B_BE_LTR_CMAC1_RX_USE_PG_TH_MASK, 0xC0),
        ),
    ] {
        *word = *word & !mask | value;
    }
    for (reg, value) in [
        (R_BE_LTR_LATENCY_IDX3_V1, 0x9003_9003),
        (R_BE_LTR_LATENCY_IDX1_V1, 0x880B_880B),
        (R_BE_LTR_LATENCY_IDX0_V1, 0),
        (R_BE_LTR_DECISION_CTRL_V1, decision),
        (R_BE_LTR_CFG_0, first),
        (R_BE_LTR_CFG_1, second),
        (R_BE_LTR_CTRL_0, control),
    ] {
        io.write32(reg, value)?;
    }
    Ok(())
}

/// `rtw89_pci_ops_mac_post_init_be`: every channel's DMA released.
pub fn post_init<I: AxIo + ?Sized>(io: &mut I) -> Result<(), AxError> {
    latency_tolerance(io, true)?;
    trx_dma(io, Switch::Keep, Switch::On)?;
    clear32(io, R_BE_HAXI_DMA_STOP1, B_BE_STOP_WPDMA)?;
    channels(io, true)?;
    // rtw89_pci_configure_mit_be.
    field32(
        io,
        R_BE_PCIE_MIT0_TMR,
        B_BE_PCIE_MIT0_RX_TMR_MASK,
        BE_MIT0_TMR_UNIT_1MS,
    )?;
    let count = io.read32(R_BE_PCIE_MIT0_CNT)?;
    io.write32(
        R_BE_PCIE_MIT0_CNT,
        count & !(B_BE_PCIE_RX_MIT0_CNT_MASK | B_BE_PCIE_RX_MIT0_TMR_CNT_MASK)
            | bits(B_BE_PCIE_RX_MIT0_CNT_MASK, MIT_COUNT)
            | bits(B_BE_PCIE_RX_MIT0_TMR_CNT_MASK, 2),
    )
}

/// `rtw89_pci_ops_mac_pre_deinit_be`. Every step runs whatever an earlier one
/// returned; the first error is returned.
pub fn deinit<I: AxIo + ?Sized>(io: &mut I, rx_entries: u16) -> Result<(), AxError> {
    let wake = clear32(io, R_BE_HCI_OPT_CTRL, BIT_WAKE_CTRL_V1);
    if io.read32(R_BE_IC_PWR_STATE)? & B_BE_WLMAC_PWR_STE_MASK == 0 {
        return wake;
    }
    let dma = trx_dma(io, Switch::Off, Switch::Off);
    let indices = clear_indices(io, rx_entries);
    wake.and(dma).and(indices)
}

/// DMA stopped without waiting, as [`before_rings`] stops it first.
pub fn stop_dma<I: AxIo + ?Sized>(io: &mut I) -> Result<(), AxError> {
    set32(io, R_BE_HAXI_DMA_STOP1, B_BE_STOP_WPDMA)?;
    trx_dma(io, Switch::Off, Switch::Off)
}

/// `rtw89_pci_disable_eq_be`, once at probe: the PCIe receiver's offset and
/// out-of-band levels fixed at what the chip measured, unless they already
/// are. Link power saving is off while it does.
pub fn disable_equalizer<I: AxIo + ?Sized>(io: &mut I) -> Result<(), AxError> {
    const GENERATIONS: [u32; 2] = [
        R_RAC_DIRECT_OFFSET_BE_LANE0_G1,
        R_RAC_DIRECT_OFFSET_BE_LANE0_G2,
    ];
    let first = GENERATIONS[0];
    let read = |io: &mut I, reg: u32, mask: u32| -> Result<u16, AxError> {
        Ok((io.read16(reg)? & mask as u16) >> mask.trailing_zeros())
    };
    let mut done = true;
    for phy in GENERATIONS {
        done &= read(io, phy + RAC_ANA09 * RAC_MULT, BAC_OOBS_SEL)? != 0;
    }
    if done {
        return Ok(());
    }
    let link = io.read32(R_BE_PCIE_MIX_CFG)?;
    clear32(io, R_BE_PCIE_MIX_CFG, B_BE_RTK_ASPM_CTRL_MASK)?;
    for phy in GENERATIONS {
        clear16(io, phy + RAC_ANA19 * RAC_MULT, B_PCIE_BIT_RD_SEL as u16)?;
    }
    let offset = read(io, first + RAC_ANA1F * RAC_MULT, OFFSET_CAL_MASK)?;
    for phy in GENERATIONS {
        field16(
            io,
            phy + RAC_ANA0B * RAC_MULT,
            MANUAL_LVL_MASK as u16,
            offset,
        )?;
        clear16(io, phy + RAC_ANA0D * RAC_MULT, OFFSET_CAL_MODE as u16)?;
    }
    for phy in GENERATIONS {
        set16(io, phy + RAC_ANA0D * RAC_MULT, BAC_RX_TEST_EN as u16)?;
        field16(
            io,
            phy + RAC_ANA10 * RAC_MULT,
            ADDR_SEL_MASK as u16,
            ADDR_SEL_VAL as u16,
        )?;
        clear16(io, phy + RAC_ANA10 * RAC_MULT, B_PCIE_BIT_PINOUT_DIS as u16)?;
        set16(io, phy + RAC_ANA19 * RAC_MULT, B_PCIE_BIT_RD_SEL as u16)?;
    }
    let level = read(io, first + RAC_ANA1F * RAC_MULT, OOBS_LEVEL_MASK)?;
    for phy in GENERATIONS {
        field16(io, phy + RAC_ANA03 * RAC_MULT, OOBS_SEN_MASK as u16, level)?;
        set16(io, phy + RAC_ANA09 * RAC_MULT, BAC_OOBS_SEL as u16)?;
    }
    io.write32(R_BE_PCIE_MIX_CFG, link)
}
