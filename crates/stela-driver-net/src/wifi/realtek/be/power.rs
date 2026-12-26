// SPDX-License-Identifier: GPL-2.0 OR BSD-3-Clause
// Copyright(c) 2019-2023  Realtek Corporation
//! RTL8922AE (PCIe) XTAL SI access and MAC power, from
//! `rtw89_mac_write_xtal_si_be` / `rtw89_mac_read_xtal_si_be`
//! (`mac_be.c:412-472`), `rtw89_mac_reset_pwr_state_be` (`mac_be.c:474-601`)
//! and `rtw8922a_pwr_on_func` / `rtw8922a_pwr_off_func` (`rtw8922a.c`). Only
//! the PCIe branches are ported. The efuse reads, scoreboard and interrupt
//! clear that `rtw89_mac_power_switch` adds are the caller's.
use super::CHIP_CAV;
use super::regs::*;
use crate::wifi::realtek::ax::io::{
    AxError, AxIo, clear8, clear32, poll32, poll32_value, set8, set32,
};

const POLL_US: u64 = 1_000;
const POWER_TIMEOUT_US: u64 = 3_000_000;
const RESET_TIMEOUT_US: u64 = 2_000_000;

/// `u32_encode_bits`.
pub(super) const fn bits(mask: u32, value: u32) -> u32 {
    (value << mask.trailing_zeros()) & mask
}

fn si_command<I: AxIo + ?Sized>(io: &mut I, command: u32) -> Result<u32, AxError> {
    io.write32(R_BE_WLAN_XTAL_SI_CTRL, command | B_BE_WL_XTAL_SI_CMD_POLL)?;
    poll32_value(
        io,
        R_BE_WLAN_XTAL_SI_CTRL,
        B_BE_WL_XTAL_SI_CMD_POLL,
        0,
        50,
        50_000,
    )
}

/// `rtw89_mac_write_xtal_si_be`. Linux only warns when the word polled does
/// not echo the write, which changes nothing it does; that is not ported.
pub fn xtal_si_write<I: AxIo + ?Sized>(
    io: &mut I,
    offset: u32,
    value: u32,
    mask: u32,
) -> Result<(), AxError> {
    si_command(
        io,
        bits(B_BE_WL_XTAL_SI_ADDR_MASK, offset)
            | bits(B_BE_WL_XTAL_SI_DATA_MASK, value)
            | bits(B_BE_WL_XTAL_SI_BITMASK_MASK, mask)
            | bits(B_BE_WL_XTAL_SI_MODE_MASK, XTAL_SI_NORMAL_WRITE),
    )
    .map(|_| ())
}

/// `rtw89_mac_read_xtal_si_be`.
pub fn xtal_si_read<I: AxIo + ?Sized>(io: &mut I, offset: u32) -> Result<u8, AxError> {
    let done = si_command(
        io,
        bits(B_BE_WL_XTAL_SI_ADDR_MASK, offset)
            | bits(B_BE_WL_XTAL_SI_MODE_MASK, XTAL_SI_NORMAL_READ),
    )?;
    Ok(((done & B_BE_WL_XTAL_SI_DATA_MASK) >> B_BE_WL_XTAL_SI_DATA_MASK.trailing_zeros()) as u8)
}

/// The bus side let go before the MAC's state is changed: the HAXI DMA's
/// I/O, then the WLAN's, each until it reads idle.
fn release_io<I: AxIo + ?Sized>(io: &mut I) -> Result<(), AxError> {
    let dma = B_BE_HAXIDMA_IO_ST | B_BE_HAXIDMA_BACKUP_RESTORE_ST;
    clear32(io, R_BE_HCI_OPT_CTRL, B_BE_HAXIDMA_IO_EN)?;
    poll32(io, R_BE_HCI_OPT_CTRL, dma, 0, POLL_US, RESET_TIMEOUT_US)?;
    clear32(io, R_BE_HCI_OPT_CTRL, B_BE_HCI_WLAN_IO_EN)?;
    poll32(
        io,
        R_BE_HCI_OPT_CTRL,
        B_BE_HCI_WLAN_IO_ST,
        0,
        POLL_US,
        RESET_TIMEOUT_US,
    )
}

/// The MAC turned off, as the on and power-save branches both end.
fn turn_off<I: AxIo + ?Sized>(io: &mut I) -> Result<(), AxError> {
    set32(io, R_BE_SYS_PW_CTRL, B_BE_EN_WLON)?;
    set32(io, R_BE_SYS_PW_CTRL, B_BE_APFM_OFFMAC)?;
    poll32(
        io,
        R_BE_SYS_PW_CTRL,
        B_BE_APFM_OFFMAC,
        0,
        POLL_US,
        RESET_TIMEOUT_US,
    )
}

/// `rtw89_mac_reset_pwr_state_be`: whatever state the last driver or a warm
/// restart left the MAC in, bring it to off before it is powered on. Unlike
/// an AX chip, one found on or in power save is stopped, not refused.
pub fn reset_power_state<I: AxIo + ?Sized>(io: &mut I) -> Result<(), AxError> {
    let monitor = io.read32(R_BE_SYSON_FSM_MON)?;
    io.write32(R_BE_SYSON_FSM_MON, monitor & WLAN_FSM_MASK | WLAN_FSM_SET)?;
    poll32(
        io,
        R_BE_SYSON_FSM_MON,
        WLAN_FSM_STATE_MASK,
        bits(WLAN_FSM_STATE_MASK, WLAN_FSM_IDLE),
        POLL_US,
        RESET_TIMEOUT_US,
    )?;
    let state = io.read32(R_BE_IC_PWR_STATE)?;
    if state == u32::MAX {
        return Err(AxError::AllOnes {
            register: R_BE_IC_PWR_STATE,
        });
    }
    match (state & B_BE_WLMAC_PWR_STE_MASK) >> B_BE_WLMAC_PWR_STE_MASK.trailing_zeros() {
        MAC_AX_MAC_OFF => release_io(io)?,
        MAC_AX_MAC_ON => {
            release_io(io)?;
            turn_off(io)?;
        }
        MAC_AX_MAC_LPS => {
            release_io(io)?;
            set32(io, R_BE_WLLPS_CTRL, B_BE_FORCE_LEAVE_LPS)?;
            poll32(
                io,
                R_BE_IC_PWR_STATE,
                B_BE_WLMAC_PWR_STE_MASK,
                bits(B_BE_WLMAC_PWR_STE_MASK, MAC_AX_MAC_ON),
                POLL_US,
                RESET_TIMEOUT_US,
            )?;
            turn_off(io)?;
            clear32(io, R_BE_WLLPS_CTRL, B_BE_FORCE_LEAVE_LPS)?;
        }
        // Linux does nothing in the state it does not define.
        _ => return Ok(()),
    }
    clear32(io, R_BE_SYS_PW_CTRL, B_BE_EN_WLON)?;
    clear32(io, R_BE_SYS_PW_CTRL, B_BE_APFM_SWLPS)
}

/// One wait of the power sequences: 1 ms steps, 3 s at most.
fn wait<I: AxIo + ?Sized>(io: &mut I, reg: u32, mask: u32, want: u32) -> Result<(), AxError> {
    poll32(io, reg, mask, want, POLL_US, POWER_TIMEOUT_US)
}

/// `rtw8922a_pwr_on_func` for PCIe, at chip cut `cut`.
pub fn power_on<I: AxIo + ?Sized>(io: &mut I, cut: u8) -> Result<(), AxError> {
    clear32(
        io,
        R_BE_SYS_PW_CTRL,
        B_BE_AFSM_WLSUS_EN | B_BE_AFSM_PCIE_SUS_EN,
    )?;
    set32(io, R_BE_SYS_PW_CTRL, B_BE_DIS_WLBT_PDNSUSEN_SOPC)?;
    set32(io, R_BE_WLLPS_CTRL, B_BE_DIS_WLBT_LPSEN_LOPC)?;
    clear32(io, R_BE_SYS_PW_CTRL, B_BE_APDM_HPDN)?;
    clear32(io, R_BE_SYS_PW_CTRL, B_BE_APFM_SWLPS)?;
    wait(io, R_BE_SYS_PW_CTRL, B_BE_RDY_SYSPWR, B_BE_RDY_SYSPWR)?;

    set32(io, R_BE_SYS_PW_CTRL, B_BE_EN_WLON)?;
    set32(
        io,
        R_BE_WLRESUME_CTRL,
        B_BE_LPSROP_CMAC0 | B_BE_LPSROP_CMAC1,
    )?;
    set32(io, R_BE_SYS_PW_CTRL, B_BE_APFN_ONMAC)?;
    wait(io, R_BE_SYS_PW_CTRL, B_BE_APFN_ONMAC, 0)?;

    clear32(io, R_BE_AFE_ON_CTRL1, B_BE_REG_CK_MON_CK960M_EN)?;
    set8(
        io,
        R_BE_ANAPAR_POW_MAC,
        (B_BE_POW_PC_LDO_PORT0 | B_BE_POW_PC_LDO_PORT1) as u8,
    )?;
    clear32(
        io,
        R_BE_FEN_RST_ENABLE,
        B_BE_R_SYM_ISO_ADDA_P02PP | B_BE_R_SYM_ISO_ADDA_P12PP,
    )?;
    set8(io, R_BE_PLATFORM_ENABLE, B_BE_PLATFORM_EN as u8)?;

    set32(io, R_BE_HCI_OPT_CTRL, B_BE_HAXIDMA_IO_EN)?;
    wait(
        io,
        R_BE_HCI_OPT_CTRL,
        B_BE_HAXIDMA_IO_ST,
        B_BE_HAXIDMA_IO_ST,
    )?;
    wait(io, R_BE_HCI_OPT_CTRL, B_BE_HAXIDMA_BACKUP_RESTORE_ST, 0)?;
    set32(io, R_BE_HCI_OPT_CTRL, B_BE_HCI_WLAN_IO_EN)?;
    wait(
        io,
        R_BE_HCI_OPT_CTRL,
        B_BE_HCI_WLAN_IO_ST,
        B_BE_HCI_WLAN_IO_ST,
    )?;
    clear32(io, R_BE_SYS_SDIO_CTRL, B_BE_PCIE_FORCE_IBX_EN)?;

    xtal_si_write(io, XTAL_SI_PLL, 0x02, 0x02)?;
    xtal_si_write(io, XTAL_SI_PLL, 0x01, 0x01)?;
    set32(io, R_BE_SYS_ADIE_PAD_PWR_CTRL, B_BE_SYM_PADPDN_WL_RFC1_1P3)?;
    xtal_si_write(io, XTAL_SI_ANAPAR_WL, 0x40, 0x40)?;
    set32(io, R_BE_SYS_ADIE_PAD_PWR_CTRL, B_BE_SYM_PADPDN_WL_RFC0_1P3)?;
    for (offset, value, mask) in [
        (XTAL_SI_ANAPAR_WL, 0x20, 0x20),
        (XTAL_SI_ANAPAR_WL, 0x04, 0x04),
        (XTAL_SI_ANAPAR_WL, 0x08, 0x08),
        (XTAL_SI_ANAPAR_WL, 0, 0x10),
        (XTAL_SI_WL_RFC_S0, 0xEB, 0xFF),
        (XTAL_SI_WL_RFC_S1, 0xEB, 0xFF),
        (XTAL_SI_ANAPAR_WL, 0x01, 0x01),
        (XTAL_SI_ANAPAR_WL, 0x02, 0x02),
        (XTAL_SI_ANAPAR_WL, 0, 0x80),
        (XTAL_SI_XREF_RF1, 0, 0x40),
        (XTAL_SI_XREF_RF2, 0, 0x40),
        (XTAL_SI_PLL_1, 0x40, 0x60),
        (XTAL_SI_SRAM_CTRL, 0, XTAL_SI_SRAM_DIS),
    ] {
        xtal_si_write(io, offset, value, mask)?;
    }

    if cut != CHIP_CAV {
        set32(io, R_BE_PMC_DBG_CTRL2, B_BE_SYSON_DIS_PMCR_BE_WRMSK)?;
        set32(io, R_BE_SYS_ISO_CTRL, B_BE_ISO_EB2CORE)?;
        clear32(io, R_BE_SYS_ISO_CTRL, B_BE_PWC_EV2EF_B)?;
        io.delay_us(1_000);
        clear32(io, R_BE_SYS_ISO_CTRL, B_BE_PWC_EV2EF_S)?;
        clear32(io, R_BE_PMC_DBG_CTRL2, B_BE_SYSON_DIS_PMCR_BE_WRMSK)?;
    }

    set32(
        io,
        R_BE_DMAC_FUNC_EN,
        B_BE_MAC_FUNC_EN
            | B_BE_DMAC_FUNC_EN
            | B_BE_MPDU_PROC_EN
            | B_BE_WD_RLS_EN
            | B_BE_DLE_WDE_EN
            | B_BE_TXPKT_CTRL_EN
            | B_BE_STA_SCH_EN
            | B_BE_DLE_PLE_EN
            | B_BE_PKT_BUF_EN
            | B_BE_DMAC_TBL_EN
            | B_BE_PKT_IN_EN
            | B_BE_DLE_CPUIO_EN
            | B_BE_DISPATCHER_EN
            | B_BE_BBRPT_EN
            | B_BE_MAC_SEC_EN
            | B_BE_H_AXIDMA_EN
            | B_BE_DMAC_MLO_EN
            | B_BE_PLRLS_EN
            | B_BE_P_AXIDMA_EN
            | B_BE_DLE_DATACPUIO_EN
            | B_BE_LTR_CTL_EN,
    )?;
    set32(
        io,
        R_BE_CMAC_SHARE_FUNC_EN,
        B_BE_CMAC_SHARE_EN | B_BE_RESPBA_EN | B_BE_ADDRSRCH_EN | B_BE_BTCOEX_EN,
    )?;
    set32(
        io,
        R_BE_CMAC_FUNC_EN,
        B_BE_CMAC_EN
            | B_BE_CMAC_TXEN
            | B_BE_CMAC_RXEN
            | B_BE_SIGB_EN
            | B_BE_PHYINTF_EN
            | B_BE_CMAC_DMA_EN
            | B_BE_PTCLTOP_EN
            | B_BE_SCHEDULER_EN
            | B_BE_TMAC_EN
            | B_BE_RMAC_EN
            | B_BE_TXTIME_EN
            | B_BE_RESP_PKTCTL_EN,
    )?;
    set32(
        io,
        R_BE_FEN_RST_ENABLE,
        B_BE_FEN_BB_IP_RSTN | B_BE_FEN_BBPLAT_RSTB,
    )
}

/// `rtw8922a_pwr_off_func` for PCIe.
pub fn power_off<I: AxIo + ?Sized>(io: &mut I) -> Result<(), AxError> {
    for (offset, value, mask) in [
        (XTAL_SI_ANAPAR_WL, 0x10, 0x10),
        (XTAL_SI_ANAPAR_WL, 0, 0x08),
        (XTAL_SI_ANAPAR_WL, 0, 0x04),
        (XTAL_SI_WL_RFC_S0, 0xC6, 0xFF),
        (XTAL_SI_WL_RFC_S1, 0xC6, 0xFF),
        (XTAL_SI_ANAPAR_WL, 0x80, 0x80),
        (XTAL_SI_ANAPAR_WL, 0, 0x02),
        (XTAL_SI_ANAPAR_WL, 0, 0x01),
        (XTAL_SI_PLL, 0x02, 0xFF),
        (XTAL_SI_PLL, 0x00, 0xFF),
    ] {
        xtal_si_write(io, offset, value, mask)?;
    }
    set32(
        io,
        R_BE_FEN_RST_ENABLE,
        B_BE_R_SYM_ISO_ADDA_P02PP | B_BE_R_SYM_ISO_ADDA_P12PP,
    )?;
    clear8(
        io,
        R_BE_ANAPAR_POW_MAC,
        (B_BE_POW_PC_LDO_PORT0 | B_BE_POW_PC_LDO_PORT1) as u8,
    )?;
    set32(io, R_BE_SYS_PW_CTRL, B_BE_EN_WLON)?;
    clear8(
        io,
        R_BE_FEN_RST_ENABLE,
        (B_BE_FEN_BB_IP_RSTN | B_BE_FEN_BBPLAT_RSTB) as u8,
    )?;
    clear32(io, R_BE_SYS_ADIE_PAD_PWR_CTRL, B_BE_SYM_PADPDN_WL_RFC0_1P3)?;
    xtal_si_write(io, XTAL_SI_ANAPAR_WL, 0, 0x20)?;
    clear32(io, R_BE_SYS_ADIE_PAD_PWR_CTRL, B_BE_SYM_PADPDN_WL_RFC1_1P3)?;
    xtal_si_write(io, XTAL_SI_ANAPAR_WL, 0, 0x40)?;

    clear32(io, R_BE_HCI_OPT_CTRL, B_BE_HAXIDMA_IO_EN)?;
    wait(io, R_BE_HCI_OPT_CTRL, B_BE_HAXIDMA_IO_ST, 0)?;
    wait(io, R_BE_HCI_OPT_CTRL, B_BE_HAXIDMA_BACKUP_RESTORE_ST, 0)?;
    clear32(io, R_BE_HCI_OPT_CTRL, B_BE_HCI_WLAN_IO_EN)?;
    wait(io, R_BE_HCI_OPT_CTRL, B_BE_HCI_WLAN_IO_ST, 0)?;

    set32(io, R_BE_SYS_PW_CTRL, B_BE_APFM_OFFMAC)?;
    wait(io, R_BE_SYS_PW_CTRL, B_BE_APFM_OFFMAC, 0)?;
    io.write32(R_BE_WLLPS_CTRL, 0x0000_A1B2)?;
    clear32(io, R_BE_SYS_PW_CTRL, B_BE_XTAL_OFF_A_DIE)?;
    set32(io, R_BE_SYS_PW_CTRL, B_BE_APFM_SWLPS)?;
    io.write32(R_BE_UDM1, 0)
}
