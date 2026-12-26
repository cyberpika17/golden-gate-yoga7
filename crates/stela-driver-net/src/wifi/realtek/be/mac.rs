// SPDX-License-Identifier: GPL-2.0 OR BSD-3-Clause
// Copyright(c) 2019-2023  Realtek Corporation
//! RTL8922AE MAC set-up on PCIe, both bands as Linux always starts this chip
//! (`RTW89_QTA_DBCC`), from `mac_be.c` and the parts of
//! `mac.c` it runs through: [`pre_init`] is `rtw89_mac_dmac_pre_init` after
//! `rtw89_mac_ctrl_hci_dma_trx(true)`, the layout the firmware download uses;
//! [`sys_init`] and [`trx_init`] are `sys_init_be` and `trx_init_be`, run once
//! the firmware is up. RTL8922D branches are not ported.
use super::CHIP_CAV;
use super::power::bits;
use super::regs::*;
use crate::wifi::realtek::ax::io::{
    AxError, AxIo, Polled, clear8, clear32, field32, poll_sample_atomic, poll32, poll32_atomic,
    set8, set16, set32,
};

/// `struct rtw89_dle_mem`, `[WDE hif, wcpu, pkt_in, cpu_io]` and the PLE
/// quotas in register order, as minimum and maximum.
struct Layout {
    wde_linked: u32,
    ple_linked: u32,
    wde: [u32; 4],
    ple_min: [u32; 13],
    ple_max: [u32; 13],
}

/// `ple_size0_v1` and `ple_size3_v1` both start here, past the WDE pages.
const PLE_START: u32 = 212_992;
/// `DLE_BOUND_UNIT`.
const BOUND_UNIT: u32 = 8 * 1024;
/// `rtw8922a_dle_mem_pcie[RTW89_QTA_DLFW]`: `wde_size3_v1`, `ple_size3_v1`,
/// `wde_qt4` and `ple_qt9`.
const DOWNLOAD: Layout = Layout {
    wde_linked: 0,
    ple_linked: 2928,
    wde: [0; 4],
    ple_min: [0, 0, 32, 256, 0, 0, 0, 0, 0, 0, 1, 0, 0],
    ple_max: [0, 0, 32, 256, 0, 0, 0, 0, 0, 0, 1, 0, 0],
};
/// `rtw8922a_dle_mem_pcie[RTW89_QTA_DBCC]`, the same as its SCC: `wde_size0_v1`, `ple_size0_v1`,
/// `wde_qt0_v1`, `ple_qt0` and `ple_qt1`.
const RUN: Layout = Layout {
    wde_linked: 3328,
    ple_linked: 2688,
    wde: [3302, 6, 0, 20],
    ple_min: [320, 320, 32, 16, 13, 13, 292, 292, 64, 18, 1, 4, 0],
    ple_max: [
        320, 320, 32, 16, 1316, 1316, 1595, 1595, 1367, 1321, 1, 1307, 0,
    ],
};
// dle_used_size against the chip's 589824-byte FIFO: 3328 WDE pages of 64
// bytes, 2928 PLE pages of 128 and rsvd1_size0.
const _: () = assert!(3328 * 64 == PLE_START);
const _: () = assert!(PLE_START + 2928 * 128 + 2048 == 589_824);
/// `ple_rsvd_qt0`: the MPDU information table's pages and each band's CSI pages.
const MPDU_INFO_PAGES: u32 = 2;
const CSI_PAGES: u32 = 107;

/// `rtw8922a_hfc_chcfg_pcie`: `{2, 1641}` for every channel, group 1 for
/// ACH4-7 and band 1's MGQ and HIQ.
const CHANNEL_PAGES: (u32, u32) = (2, 1641);
const GROUP1_CHANNELS: u32 = 0x0CF0;
const CHANNEL_COUNT: u32 = 12;
/// `rtw8922a_hfc_pubcfg_pcie`.
const GROUP_PAGES: u32 = 1651;
/// `hfc_prec_cfg_c2.h2c_prec` for the download, `hfc_prec_cfg_c0` after it.
const DOWNLOAD_H2C_PAGES: u32 = 256;
const RUN_H2C_PAGES: u32 = 32;
const RUN_CHANNEL_PAGES: u32 = 2;

/// A register of band `band` (`rtw89_mac_reg_by_idx`).
const fn at(band: u32, reg: u32) -> u32 {
    reg + band * RTW89_MAC_BE_BAND_REG_OFFSET
}

fn update32<I: AxIo + ?Sized>(
    io: &mut I,
    reg: u32,
    clear: u32,
    fields: &[(u32, u32)],
    set: u32,
) -> Result<(), AxError> {
    let mut value = io.read32(reg)? & !clear;
    for &(mask, field) in fields {
        value = value & !mask | bits(mask, field);
    }
    io.write32(reg, value | set)
}

/// `dle_quota_cfg`.
fn quotas<I: AxIo + ?Sized>(io: &mut I, layout: &Layout, cpu_floor: u32) -> Result<(), AxError> {
    let quota =
        |min, max| bits(B_BE_WDE_Q0_MIN_SIZE_MASK, min) | bits(B_BE_WDE_Q0_MAX_SIZE_MASK, max);
    let [hif, cpu, pkt_in, cpu_io] = layout.wde;
    let cpu = cpu.max(cpu_floor);
    for (reg, pages) in [
        (R_BE_WDE_QTA0_CFG, hif),
        (R_BE_WDE_QTA1_CFG, cpu),
        (R_BE_WDE_QTA2_CFG, 0),
        (R_BE_WDE_QTA3_CFG, pkt_in),
        (R_BE_WDE_QTA4_CFG, cpu_io),
    ] {
        io.write32(reg, quota(pages, pages))?;
    }
    let ple = layout.ple_min.iter().zip(layout.ple_max);
    for (reg, (&min, max)) in PLE_QUOTAS.into_iter().zip(ple) {
        io.write32(reg, quota(min, max))?;
    }
    Ok(())
}

/// `rtw89_mac_dle_init`. `cpu_floor` is the WDE minimum of the layout that
/// follows a download's (`ext_wde_min_qt_wcpu`).
fn buffers<I: AxIo + ?Sized>(io: &mut I, layout: &Layout, cpu_floor: u32) -> Result<(), AxError> {
    let enables = B_BE_DLE_WDE_EN | B_BE_DLE_PLE_EN;
    clear32(io, R_BE_DMAC_FUNC_EN, enables)?;
    set32(
        io,
        R_BE_DMAC_CLK_EN,
        B_BE_DLE_WDE_CLK_EN | B_BE_DLE_PLE_CLK_EN,
    )?;
    update32(
        io,
        R_BE_WDE_PKTBUF_CFG,
        0,
        &[
            (B_BE_WDE_PAGE_SEL_MASK, S_AX_WDE_PAGE_SEL_64),
            (B_BE_WDE_START_BOUND_MASK, 0),
            (B_BE_WDE_FREE_PAGE_NUM_MASK, layout.wde_linked),
        ],
        0,
    )?;
    update32(
        io,
        R_BE_PLE_PKTBUF_CFG,
        0,
        &[
            (B_BE_PLE_PAGE_SEL_MASK, S_AX_PLE_PAGE_SEL_128),
            (B_BE_PLE_START_BOUND_MASK, PLE_START / BOUND_UNIT),
            (B_BE_PLE_FREE_PAGE_NUM_MASK, layout.ple_linked),
        ],
        0,
    )?;
    quotas(io, layout, cpu_floor)?;
    set32(io, R_BE_DMAC_FUNC_EN, enables)?;
    for (reg, ready) in [
        (R_AX_WDE_INI_STATUS, WDE_MGN_INI_RDY),
        (R_AX_PLE_INI_STATUS, PLE_MGN_INI_RDY),
    ] {
        poll32(io, reg, ready, ready, 1, 2_000)?;
    }
    Ok(())
}

const PLE_QUOTAS: [u32; 13] = [
    R_BE_PLE_QTA0_CFG,
    R_BE_PLE_QTA1_CFG,
    R_BE_PLE_QTA2_CFG,
    R_BE_PLE_QTA3_CFG,
    R_BE_PLE_QTA4_CFG,
    R_BE_PLE_QTA5_CFG,
    R_BE_PLE_QTA6_CFG,
    R_BE_PLE_QTA7_CFG,
    R_BE_PLE_QTA8_CFG,
    R_BE_PLE_QTA9_CFG,
    R_BE_PLE_QTA10_CFG,
    R_BE_PLE_QTA11_CFG,
    R_BE_PLE_QTA12_CFG,
];
// Every quota register's fields sit where the first one's do.
const _: () = assert!(
    B_BE_WDE_Q0_MIN_SIZE_MASK == B_BE_PLE_Q0_MIN_SIZE_MASK
        && B_BE_WDE_Q0_MAX_SIZE_MASK == B_BE_PLE_Q0_MAX_SIZE_MASK
        && B_BE_WDE_Q0_MIN_SIZE_MASK == B_BE_PLE_Q12_MIN_SIZE_MASK
        && B_BE_WDE_Q0_MAX_SIZE_MASK == B_BE_PLE_Q12_MAX_SIZE_MASK
);

/// `hfc_func_en_be`.
fn flow_control<I: AxIo + ?Sized>(io: &mut I, data: bool, h2c: bool) -> Result<(), AxError> {
    let mut value = io.read32(R_BE_HCI_FC_CTRL)?;
    for (on, bit) in [(data, B_BE_HCI_FC_EN), (h2c, B_BE_HCI_FC_CH12_EN)] {
        value = if on { value | bit } else { value & !bit };
    }
    io.write32(R_BE_HCI_FC_CTRL, value)
}

/// `rtw89_mac_ctrl_hci_dma_trx(true)`, then `rtw89_mac_dmac_pre_init`.
pub fn pre_init<I: AxIo + ?Sized>(io: &mut I) -> Result<(), AxError> {
    // The same bits twice: hci_dma_trx, then rtw89_mac_hci_func_en_be.
    for _ in 0..2 {
        set32(io, R_BE_HCI_FUNC_EN, B_BE_HCI_TXDMA_EN | B_BE_HCI_RXDMA_EN)?;
    }
    field32(
        io,
        R_BE_HAXI_INIT_CFG1,
        B_BE_DMA_MODE_MASK,
        S_BE_DMA_MOD_PCIE_NO_DATA_CPU,
    )?;
    clear32(io, R_BE_HAXI_DMA_STOP1, B_BE_TX_STOP1_MASK)?;
    set32(io, R_BE_DMAC_TABLE_CTRL, B_BE_DMAC_ADDR_MODE)?;
    buffers(io, &DOWNLOAD, RUN.wde[1])?;
    flow_control(io, false, false)?;
    io.write32(
        R_BE_CH_PAGE_CTRL,
        bits(B_BE_PREC_PAGE_CH12_V1_MASK, DOWNLOAD_H2C_PAGES),
    )?;
    flow_control(io, false, true)
}

/// `rtw8922a_mac_enable_bb_rf`.
pub fn enable_bb_rf<I: AxIo + ?Sized>(io: &mut I) -> Result<(), AxError> {
    set8(io, R_BE_FEN_RST_ENABLE, BB_RESETS)?;
    io.write32(R_BE_DMAC_SYS_CR32B, 0x7FF9_7FF9)
}

/// `rtw8922a_mac_disable_bb_rf`.
pub fn disable_bb_rf<I: AxIo + ?Sized>(io: &mut I) -> Result<(), AxError> {
    clear8(io, R_BE_FEN_RST_ENABLE, BB_RESETS)
}

const BB_RESETS: u8 = (B_BE_FEN_BBPLAT_RSTB | B_BE_FEN_BB_IP_RSTN) as u8;

/// `sys_init_be`: the RTL8922A powers its DMAC and shared CMAC itself, so only
/// band 0's power and function are turned on.
pub fn sys_init<I: AxIo + ?Sized>(io: &mut I) -> Result<(), AxError> {
    cmac_enable(io, 0)
}

/// `cmac_pwr_en_be(true)` then `cmac_func_en_be(true)`.
fn cmac_enable<I: AxIo + ?Sized>(io: &mut I, band: u32) -> Result<(), AxError> {
    let (power, isolation, function) = if band == 0 {
        (
            B_BE_R_SYM_WLCMAC0_ALL_EN,
            B_BE_R_SYM_ISO_CMAC02PP,
            B_BE_CMAC0_FEN,
        )
    } else {
        (
            B_BE_R_SYM_WLCMAC1_ALL_EN,
            B_BE_R_SYM_ISO_CMAC12PP,
            B_BE_CMAC1_FEN,
        )
    };
    set32(io, R_BE_AFE_CTRL1, power)?;
    clear32(io, R_BE_FEN_RST_ENABLE, isolation)?;
    set32(io, R_BE_FEN_RST_ENABLE, function)?;
    set32(io, at(band, R_BE_CK_EN), B_BE_CK_EN_SET)?;
    set32(io, at(band, R_BE_CMAC_FUNC_EN), B_BE_CMAC_FUNC_EN_SET)
}

/// `preload_init_be`.
fn preload<I: AxIo + ?Sized>(io: &mut I, band: u32) -> Result<(), AxError> {
    let (cfg1, cfg0, entries, queues) = if band == 0 {
        (
            R_BE_TXPKTCTL_B0_PRELD_CFG1,
            R_BE_TXPKTCTL_B0_PRELD_CFG0,
            PRELD_B0_ENT_NUM,
            PRELD_B0_ACQ_ENT_NUM_8922A,
        )
    } else {
        (
            R_BE_TXPKTCTL_B1_PRELD_CFG1,
            R_BE_TXPKTCTL_B1_PRELD_CFG0,
            PRELD_B1_ENT_NUM,
            PRELD_B1_ACQ_ENT_NUM_8922A,
        )
    };
    let next = [
        (B_BE_B0_PRELD_NXT_TXENDWIN_MASK, PRELD_NEXT_WND),
        (B_BE_B0_PRELD_NXT_RSVMINSZ_MASK, PRELD_NEXT_MIN_SIZE),
    ];
    update32(io, cfg1, 0, &next, 0)?;
    let size = [
        (B_BE_B0_PRELD_CAM_G0ENTNUM_MASK, queues),
        (B_BE_B0_PRELD_CAM_G1ENTNUM_MASK, PRELD_MISCQ_ENT_NUM_8922A),
        (B_BE_B0_PRELD_USEMAXSZ_MASK, entries * PRELD_AMSDU_SIZE),
    ];
    update32(io, cfg0, 0, &size, B_BE_B0_PRELD_FEN)
}

/// `rtw89_mac_hfc_init(true, true, true)`.
fn host_flow_control<I: AxIo + ?Sized>(io: &mut I) -> Result<(), AxError> {
    flow_control(io, false, false)?;
    let (min, max) = CHANNEL_PAGES;
    for ch in 0..CHANNEL_COUNT {
        let group = if GROUP1_CHANNELS >> ch & 1 != 0 {
            B_AX_GRP
        } else {
            0
        };
        io.write32(
            R_BE_CH0_PAGE_CTRL + 4 * ch,
            bits(B_AX_MIN_PG_MASK, min) | bits(B_AX_MAX_PG_MASK, max) | group,
        )?;
    }
    io.write32(
        R_BE_PUB_PAGE_CTRL1,
        bits(B_AX_PUBPG_G0_MASK, GROUP_PAGES) | bits(B_AX_PUBPG_G1_MASK, GROUP_PAGES),
    )?;
    io.write32(R_BE_WP_PAGE_CTRL2, 0)?;
    // hfc_mix_cfg_be; the WP precisions, every full condition and the POH
    // mode are 0.
    io.write32(
        R_BE_CH_PAGE_CTRL,
        bits(B_BE_PREC_PAGE_CH011_V1_MASK, RUN_CHANNEL_PAGES)
            | bits(B_BE_PREC_PAGE_CH12_V1_MASK, RUN_H2C_PAGES),
    )?;
    io.write32(
        R_BE_PUB_PAGE_CTRL2,
        bits(B_BE_PUBPG_ALL_MASK, 2 * GROUP_PAGES),
    )?;
    io.write32(R_BE_WP_PAGE_CTRL1, 0)?;
    clear32(
        io,
        R_BE_HCI_FC_CTRL,
        B_BE_HCI_FC_MODE_MASK
            | B_BE_HCI_FC_WD_FULL_COND_MASK
            | B_BE_HCI_FC_CH12_FULL_COND_MASK
            | B_BE_HCI_FC_WP_CH07_FULL_COND_MASK
            | B_BE_HCI_FC_WP_CH811_FULL_COND_MASK,
    )?;
    flow_control(io, true, true)?;
    io.delay_us(10);
    // hfc_upd_mix_info with hfc_pub_info_chk: the public pages must add up.
    let used = io.read32(R_BE_PUB_PAGE_INFO1)?;
    let free = io.read32(R_BE_PUB_PAGE_INFO2)?;
    let field = |value: u32, mask: u32| (value & mask) >> mask.trailing_zeros();
    let total = field(used, B_BE_G0_USE_PG_MASK)
        + field(used, B_BE_G1_USE_PG_MASK)
        + field(free, B_BE_PUB_AVAL_PG_MASK);
    if total != 2 * GROUP_PAGES {
        return Err(AxError::Mac("HCI flow control public pages do not add up"));
    }
    Ok(())
}

/// `dmac_init_be(0)`.
fn dmac_init<I: AxIo + ?Sized>(io: &mut I) -> Result<(), AxError> {
    buffers(io, &RUN, 0)?;
    preload(io, 0)?;
    host_flow_control(io)?;
    // sta_sch_init_be.
    set8(io, R_BE_SS_CTRL, B_BE_SS_EN as u8)?;
    poll32(
        io,
        R_BE_SS_CTRL,
        B_BE_SS_INIT_DONE,
        B_BE_SS_INIT_DONE,
        1,
        TRXCFG_WAIT_CNT.into(),
    )?;
    set32(io, R_BE_SS_CTRL, B_BE_WARM_INIT)?;
    clear32(io, R_BE_SS_CTRL, B_BE_BAND_TRIG_EN | B_BE_BAND1_TRIG_EN)?;
    // mpdu_proc_init_be. Linux clears TX_ADDR_MLD_TO_LIK in the value it then
    // only ORs in, so the register keeps that bit as found.
    set32(io, R_BE_MPDU_PROC, B_BE_APPEND_FCS)?;
    io.write32(
        R_BE_CUT_AMSDU_CTRL,
        TRXCFG_MPDU_PROC_CUT_CTRL | B_BE_CA_CHK_ADDRCAM_EN,
    )?;
    set32(
        io,
        R_BE_HDR_SHCUT_SETTING,
        B_BE_TX_HW_SEQ_EN | B_BE_TX_HW_ACK_POLICY_EN | B_BE_TX_MAC_MPDU_PROC_EN,
    )?;
    io.write32(
        R_BE_RX_HDRTRNS,
        TRXCFG_MPDU_PROC_RX_HDR_CONV | B_BE_HC_ADDR_HIT_EN,
    )?;
    update32(
        io,
        R_BE_DISP_FWD_WLAN_0,
        0,
        &[
            (B_BE_FWD_WLAN_CPU_TYPE_0_DATA_MASK, 1),
            (B_BE_FWD_WLAN_CPU_TYPE_0_MNG_MASK, 1),
            (B_BE_FWD_WLAN_CPU_TYPE_0_CTL_MASK, 1),
            (B_BE_FWD_WLAN_CPU_TYPE_1_MASK, 1),
        ],
        0,
    )?;
    // sec_eng_init_be.
    set32(
        io,
        R_BE_SEC_ENG_CTRL,
        B_BE_CLK_EN_CGCMP
            | B_BE_CLK_EN_WAPI
            | B_BE_CLK_EN_WEP_TKIP
            | B_BE_SEC_TX_ENC
            | B_BE_SEC_RX_DEC
            | B_BE_MC_DEC
            | B_BE_BC_DEC
            | B_BE_BMC_MGNT_DEC
            | B_BE_UC_MGNT_DEC
            | B_BE_SEC_PRE_ENQUE_TX,
    )?;
    set32(io, R_BE_SEC_MPDU_PROC, B_BE_APPEND_ICV | B_BE_APPEND_MIC)?;
    // txpktctrl_init_be: the table takes the first reserved pages.
    update32(
        io,
        R_BE_TXPKTCTL_MPDUINFO_CFG,
        0,
        &[
            (B_BE_MPDUINFO_PKTID_MASK, RUN.ple_linked),
            (B_BE_MPDUINFO_B1_BADDR_MASK, MPDU_INFO_B1_OFST),
        ],
        B_BE_MPDUINFO_FEN,
    )?;
    // mlo_init_be, whose timeout is reported after its last two writes.
    set32(io, R_BE_MLO_INIT_CTL, B_BE_MLO_TABLE_REINIT)?;
    clear32(io, R_BE_MLO_INIT_CTL, B_BE_MLO_TABLE_REINIT)?;
    let table = poll32_atomic(
        io,
        R_BE_MLO_INIT_CTL,
        B_BE_MLO_TABLE_INIT_DONE,
        B_BE_MLO_TABLE_INIT_DONE,
        1,
        1_000,
    );
    set32(io, R_BE_SS_CTRL, B_BE_MLO_HW_CHGLINK_EN)?;
    set32(io, R_BE_CMAC_SHARE_ACQCHK_CFG_0, B_BE_R_MACID_ACQ_CHK_EN)?;
    table
}

/// `cmac_init_be`.
fn cmac_init<I: AxIo + ?Sized>(io: &mut I, band: u32, cut: u8) -> Result<(), AxError> {
    schedule_and_filter(io, band)?;
    respond(io, band, cut)?;
    receive(io, band)?;
    transmit(io, band)
}

/// `scheduler_init_be`, `addr_cam_init_be`, `rx_fltr_init_be`,
/// `nav_ctrl_init_be`, `spatial_reuse_init_be` and `tmac_init_be`.
fn schedule_and_filter<I: AxIo + ?Sized>(io: &mut I, band: u32) -> Result<(), AxError> {
    io.write32(
        at(band, R_BE_HE_CTN_CHK_CCA_NAV),
        B_BE_HE_CTN_CHK_CCA_P20
            | B_BE_HE_CTN_CHK_EDCCA_P20
            | B_BE_HE_CTN_CHK_CCA_BITMAP
            | B_BE_HE_CTN_CHK_EDCCA_BITMAP
            | B_BE_HE_CTN_CHK_NO_GNT_WL
            | B_BE_HE_CTN_CHK_BASIC_NAV
            | B_BE_HE_CTN_CHK_INTRA_NAV
            | B_BE_HE_CTN_CHK_TX_NAV,
    )?;
    io.write32(
        at(band, R_BE_HE_SIFS_CHK_CCA_NAV),
        B_BE_HE_SIFS_CHK_EDCCA_P20 | B_BE_HE_SIFS_CHK_EDCCA_BITMAP | B_BE_HE_SIFS_CHK_NO_GNT_WL,
    )?;
    io.write32(
        at(band, R_BE_TB_CHK_CCA_NAV),
        B_BE_TB_CHK_EDCCA_BITMAP | B_BE_TB_CHK_NO_GNT_WL | B_BE_TB_CHK_BASIC_NAV,
    )?;
    clear32(io, at(band, R_BE_CCA_CFG_0), B_BE_NO_GNT_WL_EN)?;
    field32(
        io,
        at(band, R_BE_PREBKF_CFG_0),
        B_BE_PREBKF_TIME_MASK,
        SCH_PREBKF_24US,
    )?;
    field32(
        io,
        at(band, R_BE_CTN_CFG_0),
        B_BE_PREBKF_TIME_NONAC_MASK,
        SCH_PREBKF_24US,
    )?;
    field32(io, at(band, R_BE_EDCA_BCNQ_PARAM), B_BE_BCNQ_CW_MASK, 0x32)?;
    field32(
        io,
        at(band, R_BE_EDCA_BCNQ_PARAM),
        B_BE_BCNQ_AIFS_MASK,
        BCN_IFS_25US,
    )?;

    update32(
        io,
        at(band, R_BE_ADDR_CAM_CTRL),
        0,
        &[(B_BE_ADDR_CAM_RANGE_MASK, ADDR_CAM_SERCH_RANGE)],
        B_BE_ADDR_CAM_EN | if band == 0 { B_BE_ADDR_CAM_CLR } else { 0 },
    )?;
    poll32_atomic(
        io,
        at(band, R_BE_ADDR_CAM_CTRL),
        B_BE_ADDR_CAM_CLR,
        0,
        1,
        TRXCFG_WAIT_CNT.into(),
    )?;

    for filter in [
        at(band, R_BE_MGNT_FLTR),
        at(band, R_BE_CTRL_FLTR),
        at(band, R_BE_DATA_FLTR),
    ] {
        io.write32(filter, RX_FLTR_FRAME_ACCEPT_BE)?;
    }
    io.write32(
        at(band, R_BE_RX_FLTR_OPT),
        B_BE_A_BC_CAM_MATCH
            | B_BE_A_UC_CAM_MATCH
            | B_BE_A_MC
            | B_BE_A_BC
            | B_BE_A_A1_MATCH
            | B_BE_SNIFFER_MODE
            | bits(B_BE_UID_FILTER_MASK, 15),
    )?;
    let checks = B_BE_HE_SIGB_CRC_CHK
        | B_BE_VHT_MU_SIGB_CRC_CHK
        | B_BE_VHT_SU_SIGB_CRC_CHK
        | B_BE_SIGA_CRC_CHK
        | B_BE_LSIG_PARITY_CHK_EN
        | B_BE_CCK_SIG_CHK
        | B_BE_CCK_CRC_CHK;
    io.write16(at(band, R_BE_PLCP_HDR_FLTR), checks as u16)?;

    update32(
        io,
        at(band, R_BE_WMAC_NAV_CTL),
        B_BE_WMAC_PLCP_UP_NAV_EN,
        &[(B_BE_WMAC_NAV_UPPER_MASK, NAV_25MS)],
        B_BE_WMAC_TF_UP_NAV_EN | B_BE_WMAC_NAV_UPPER_EN,
    )?;
    clear32(io, at(band, R_BE_SPECIAL_TX_SETTING), B_BE_BMC_NAV_PROTECT)?;
    set32(io, at(band, R_BE_TRXPTCL_RESP_0), B_BE_WMAC_MBA_DUR_FORCE)?;

    clear8(
        io,
        at(band, R_BE_RX_SR_CTRL),
        (B_BE_SR_EN | B_BE_SR_CTRL_PLCP_EN) as u8,
    )?;
    set8(io, at(band, R_BE_BSSID_SRC_CTRL), B_BE_PLCP_SRC_EN as u8)?;

    clear32(io, at(band, R_BE_TB_PPDU_CTRL), B_BE_QOSNULL_UPD_MUEDCA_EN)?;
    field32(
        io,
        at(band, R_BE_WMTX_TCR_BE_4),
        B_BE_EHT_HE_PPDU_4XLTF_ZLD_USTIMER_MASK,
        0x12,
    )?;
    field32(
        io,
        at(band, R_BE_WMTX_TCR_BE_4),
        B_BE_EHT_HE_PPDU_2XLTF_ZLD_USTIMER_MASK,
        0xE,
    )
}

/// `trxptcl_init_be`.
fn respond<I: AxIo + ?Sized>(io: &mut I, band: u32, cut: u8) -> Result<(), AxError> {
    update32(
        io,
        at(band, R_BE_MAC_LOOPBACK),
        B_BE_MACLBK_EN,
        &[(B_BE_MACLBK_PLCP_DLY_MASK, S_BE_MACLBK_PLCP_DLY_DEF)],
        0,
    )?;
    set32(io, at(band, R_BE_CMAC_FUNC_EN), B_BE_PHYINTF_EN)?;
    update32(
        io,
        at(band, R_BE_TRXPTCL_RESP_0),
        0,
        &[
            (B_BE_WMAC_SPEC_SIFS_CCK_MASK, WMAC_SPEC_SIFS_CCK),
            (B_BE_WMAC_SPEC_SIFS_OFDM_MASK, WMAC_SPEC_SIFS_OFDM_1115E),
        ],
        0,
    )?;
    clear32(
        io,
        at(band, R_BE_WMAC_ACK_BA_RESP_LEGACY),
        B_BE_ACK_BA_RESP_LEGACY_CHK_EDCCA,
    )?;
    clear32(
        io,
        at(band, R_BE_WMAC_ACK_BA_RESP_HE),
        B_BE_ACK_BA_RESP_HE_CHK_EDCCA,
    )?;
    clear32(
        io,
        at(band, R_BE_WMAC_ACK_BA_RESP_EHT_LEG_PUNC),
        B_BE_ACK_BA_EHT_LEG_PUNC_CHK_EDCCA,
    )?;
    set32(io, at(band, R_BE_RXTRIG_TEST_USER_2), B_BE_RXTRIG_FCSCHK_EN)?;
    // Each of these keeps only the named fields.
    clear32(
        io,
        at(band, R_BE_TRXPTCL_RESP_1),
        !(B_BE_FTM_RRSR_RATE_EN_MASK
            | B_BE_WMAC_RESP_DOPPLEB_BE_EN
            | B_BE_WMAC_RESP_DCM_EN
            | B_BE_WMAC_RESP_REF_RATE_MASK),
    )?;
    field32(
        io,
        at(band, R_BE_TRXPTCL_RESP_1),
        B_BE_WMAC_RESP_REF_RATE_SEL,
        0,
    )?;
    clear32(
        io,
        at(band, R_BE_PTCL_RRSR1),
        !(B_BE_RRSR_RATE_EN_MASK | B_BE_RRSR_CCK_MASK | B_BE_RSC_MASK),
    )?;
    clear32(
        io,
        at(band, R_BE_PTCL_RRSR0),
        !(B_BE_RRSR_OFDM_MASK | B_BE_RRSR_HT_MASK | B_BE_RRSR_VHT_MASK | B_BE_RRSR_HE_MASK),
    )?;
    if cut == CHIP_CAV {
        field32(io, at(band, R_BE_PTCL_RRSR1), B_BE_RSC_MASK, 1)?;
    }
    Ok(())
}

/// `rmac_init_be`, `resp_pktctl_init_be` and `cmac_com_init_be`.
fn receive<I: AxIo + ?Sized>(io: &mut I, band: u32) -> Result<(), AxError> {
    // rst_bacam_be.
    if band == 0 {
        field32(
            io,
            R_BE_RESPBA_CAM_CTRL,
            B_BE_BACAM_RST_MASK,
            S_BE_BACAM_RST_ALL,
        )?;
        poll32_atomic(
            io,
            R_BE_RESPBA_CAM_CTRL,
            B_BE_BACAM_RST_MASK,
            bits(B_BE_BACAM_RST_MASK, S_BE_BACAM_RST_DONE),
            1,
            1_000,
        )?;
    }
    let mut lock = u32::from(io.read16(at(band, R_BE_DLK_PROTECT_CTL))?);
    for (mask, value) in [
        (B_BE_RX_DLK_DATA_TIME_MASK, TRXCFG_RMAC_DATA_TO),
        (B_BE_RX_DLK_CCA_TIME_MASK, TRXCFG_RMAC_CCA_TO),
    ] {
        lock = lock & !mask | bits(mask, value);
    }
    io.write16(
        at(band, R_BE_DLK_PROTECT_CTL),
        (lock | B_BE_RX_DLK_RST_EN) as u16,
    )?;
    // PLD_RLS_MAX_PG pages at most, RX_SPEC_MAX_LEN bytes at most, in
    // RX_MAX_LEN_UNIT.
    const UNIT: u32 = 512;
    const PAGES: u32 = if RUN.ple_min[6] < 127 {
        RUN.ple_min[6]
    } else {
        127
    };
    const LONGEST: u32 = if PAGES * 128 < 11_454 + UNIT {
        PAGES * 128
    } else {
        11_454 + UNIT
    };
    field32(
        io,
        at(band, R_BE_RX_FLTR_OPT),
        B_BE_RX_MPDU_MAX_LEN_MASK,
        LONGEST / UNIT,
    )?;
    clear8(
        io,
        at(band, R_BE_PLCP_HDR_FLTR),
        B_BE_VHT_SU_SIGB_CRC_CHK as u8,
    )?;
    set16(io, at(band, R_BE_RCR), B_BE_BUSY_CHKSN as u16)?;
    set16(
        io,
        at(band, R_BE_RX_PLCP_EXT_OPTION_1),
        B_BE_PLCP_SU_PSDU_LEN_SRC as u16,
    )?;

    field32(
        io,
        at(band, R_BE_RESP_CSI_RESERVED_PAGE),
        B_BE_CSI_RESERVED_START_PAGE_MASK,
        RUN.ple_linked + MPDU_INFO_PAGES + band * CSI_PAGES,
    )?;
    field32(
        io,
        at(band, R_BE_RESP_CSI_RESERVED_PAGE),
        B_BE_CSI_RESERVED_PAGE_NUM_MASK,
        CSI_PAGES + 1,
    )?;

    let (reg, widths) = if band == 0 {
        (
            R_BE_TX_SUB_BAND_VALUE,
            [
                S_BE_TXSB_20M_8,
                S_BE_TXSB_40M_4,
                S_BE_TXSB_80M_2,
                S_BE_TXSB_160M_1,
            ],
        )
    } else {
        (
            R_BE_TX_SUB_BAND_VALUE_C1,
            [
                S_BE_TXSB_20M_2,
                S_BE_TXSB_40M_1,
                S_BE_TXSB_80M_0,
                S_BE_TXSB_160M_0,
            ],
        )
    };
    let [w20, w40, w80, w160] = widths;
    let fields = [
        (B_BE_TXSB_20M_MASK, w20),
        (B_BE_TXSB_40M_MASK, w40),
        (B_BE_TXSB_80M_MASK, w80),
        (B_BE_TXSB_160M_MASK, w160),
    ];
    update32(io, reg, 0, &fields, 0)
}

/// `ptcl_init_be` without its preload step, which `rtw89_mac_chk_preload_allow`
/// leaves out for this chip, and `cmac_dma_init_be`.
fn transmit<I: AxIo + ?Sized>(io: &mut I, band: u32) -> Result<(), AxError> {
    update32(
        io,
        at(band, R_BE_SIFS_SETTING),
        0,
        &[
            (B_BE_HW_CTS2SELF_PKT_LEN_TH_MASK, S_AX_CTS2S_TH_1K),
            (B_BE_HW_CTS2SELF_PKT_LEN_TH_TWW_MASK, S_AX_CTS2S_TH_SEC_256B),
        ],
        B_BE_HW_CTS2SELF_EN,
    )?;
    update32(
        io,
        at(band, R_BE_PTCL_FSM_MON),
        B_BE_PTCL_TX_ARB_TO_MODE,
        &[(B_BE_PTCL_TX_ARB_TO_THR_MASK, S_AX_PTCL_TO_2MS)],
        0,
    )?;
    let off = B_BE_PTCL_TRIGGER_SS_EN_0 | B_BE_PTCL_TRIGGER_SS_EN_1 | B_BE_PTCL_TRIGGER_SS_EN_UL;
    let common = io.read8(at(band, R_BE_PTCL_COMMON_SETTING_0))?;
    io.write8(
        at(band, R_BE_PTCL_COMMON_SETTING_0),
        (common | (B_BE_CMAC_TX_MODE_0 | B_BE_CMAC_TX_MODE_1) as u8) & !(off as u8),
    )?;
    field32(
        io,
        at(band, R_BE_AMPDU_AGG_LIMIT),
        B_BE_AMPDU_MAX_TIME_MASK,
        AMPDU_MAX_TIME,
    )?;
    update32(
        io,
        at(band, R_BE_RX_CTRL_1),
        0,
        &[
            (B_BE_RXDMA_TXRPT_QUEUE_ID_SW_MASK, WLCPU_RXCH2_QID),
            (B_BE_RXDMA_F2PCMDRPT_QUEUE_ID_SW_MASK, WLCPU_RXCH2_QID),
        ],
        0,
    )
}

macro_rules! imr {
    ($($reg:ident, $clear:ident, $set:ident;)*) => { [$(($reg, $clear, $set)),*] };
}

/// `rtw8922a_imr_dmac_regs`: register, bits cleared, bits set.
const DMAC_INTERRUPTS: [(u32, u32, u32); 24] = imr! {
    R_BE_DISP_HOST_IMR, B_BE_DISP_HOST_IMR_CLR, B_BE_DISP_HOST_IMR_SET;
    R_BE_DISP_CPU_IMR, B_BE_DISP_CPU_IMR_CLR, B_BE_DISP_CPU_IMR_SET;
    R_BE_DISP_OTHER_IMR, B_BE_DISP_OTHER_IMR_CLR, B_BE_DISP_OTHER_IMR_SET;
    R_BE_PKTIN_ERR_IMR, B_BE_PKTIN_ERR_IMR_CLR, B_BE_PKTIN_ERR_IMR_SET;
    R_BE_INTERRUPT_MASK_REG, B_BE_INTERRUPT_MASK_REG_CLR, B_BE_INTERRUPT_MASK_REG_SET;
    R_BE_MLO_ERR_IDCT_IMR, B_BE_MLO_ERR_IDCT_IMR_CLR, B_BE_MLO_ERR_IDCT_IMR_SET;
    R_BE_MPDU_TX_ERR_IMR, B_BE_MPDU_TX_ERR_IMR_CLR, B_BE_MPDU_TX_ERR_IMR_SET;
    R_BE_MPDU_RX_ERR_IMR, B_BE_MPDU_RX_ERR_IMR_CLR, B_BE_MPDU_RX_ERR_IMR_SET;
    R_BE_SEC_ERROR_IMR, B_BE_SEC_ERROR_IMR_CLR, B_BE_SEC_ERROR_IMR_SET;
    R_BE_CPUIO_ERR_IMR, B_BE_CPUIO_ERR_IMR_CLR, B_BE_CPUIO_ERR_IMR_SET;
    R_BE_WDE_ERR_IMR, B_BE_WDE_ERR_IMR_CLR, B_BE_WDE_ERR_IMR_SET;
    R_BE_WDE_ERR1_IMR, B_BE_WDE_ERR1_IMR_CLR, B_BE_WDE_ERR1_IMR_SET;
    R_BE_PLE_ERR_IMR, B_BE_PLE_ERR_IMR_CLR, B_BE_PLE_ERR_IMR_SET;
    R_BE_PLE_ERRFLAG1_IMR, B_BE_PLE_ERRFLAG1_IMR_CLR, B_BE_PLE_ERRFLAG1_IMR_SET;
    R_BE_WDRLS_ERR_IMR, B_BE_WDRLS_ERR_IMR_CLR, B_BE_WDRLS_ERR_IMR_SET;
    R_BE_TXPKTCTL_B0_ERRFLAG_IMR, B_BE_TXPKTCTL_B0_ERRFLAG_IMR_CLR, B_BE_TXPKTCTL_B0_ERRFLAG_IMR_SET;
    R_BE_TXPKTCTL_B1_ERRFLAG_IMR, B_BE_TXPKTCTL_B1_ERRFLAG_IMR_CLR, B_BE_TXPKTCTL_B1_ERRFLAG_IMR_SET;
    R_BE_BBRPT_COM_ERR_IMR, B_BE_BBRPT_COM_ERR_IMR_CLR, B_BE_BBRPT_COM_ERR_IMR_SET;
    R_BE_BBRPT_CHINFO_ERR_IMR, B_BE_BBRPT_CHINFO_ERR_IMR_CLR, B_BE_BBRPT_CHINFO_ERR_IMR_SET;
    R_BE_BBRPT_DFS_ERR_IMR, B_BE_BBRPT_DFS_ERR_IMR_CLR, B_BE_BBRPT_DFS_ERR_IMR_SET;
    R_BE_LA_ERRFLAG_IMR, B_BE_LA_ERRFLAG_IMR_CLR, B_BE_LA_ERRFLAG_IMR_SET;
    R_BE_CH_INFO_DBGFLAG_IMR, B_BE_CH_INFO_DBGFLAG_IMR_CLR, B_BE_CH_INFO_DBGFLAG_IMR_SET;
    R_BE_PLRLS_ERR_IMR, B_BE_PLRLS_ERR_IMR_CLR, B_BE_PLRLS_ERR_IMR_SET;
    R_BE_HAXI_IDCT_MSK, B_BE_HAXI_IDCT_MSK_CLR, B_BE_HAXI_IDCT_MSK_SET;
};

/// `rtw8922a_imr_cmac_regs`, of each band.
const CMAC_INTERRUPTS: [(u32, u32, u32); 12] = imr! {
    R_BE_RESP_IMR, B_BE_RESP_IMR_CLR, B_BE_RESP_IMR_SET;
    R_BE_RX_ERROR_FLAG_IMR, B_BE_RX_ERROR_FLAG_IMR_CLR, B_BE_RX_ERROR_FLAG_IMR_SET;
    R_BE_TX_ERROR_FLAG_IMR, B_BE_TX_ERROR_FLAG_IMR_CLR, B_BE_TX_ERROR_FLAG_IMR_SET;
    R_BE_RX_ERROR_FLAG_IMR_1, B_BE_TX_ERROR_FLAG_IMR_1_CLR, B_BE_TX_ERROR_FLAG_IMR_1_SET;
    R_BE_PTCL_IMR1, B_BE_PTCL_IMR1_CLR, B_BE_PTCL_IMR1_SET;
    R_BE_PTCL_IMR0, B_BE_PTCL_IMR0_CLR, B_BE_PTCL_IMR0_SET;
    R_BE_PTCL_IMR_2, B_BE_PTCL_IMR_2_CLR, B_BE_PTCL_IMR_2_SET;
    R_BE_SCHEDULE_ERR_IMR, B_BE_SCHEDULE_ERR_IMR_CLR, B_BE_SCHEDULE_ERR_IMR_SET;
    R_BE_C0_TXPWR_IMR, B_BE_C0_TXPWR_IMR_CLR, B_BE_C0_TXPWR_IMR_SET;
    R_BE_TRXPTCL_ERROR_INDICA_MASK, B_BE_TRXPTCL_ERROR_INDICA_MASK_CLR, B_BE_TRXPTCL_ERROR_INDICA_MASK_SET;
    R_BE_RX_ERR_IMR, B_BE_RX_ERR_IMR_CLR, B_BE_RX_ERR_IMR_SET;
    R_BE_PHYINFO_ERR_IMR_V1, B_BE_PHYINFO_ERR_IMR_V1_CLR, B_BE_PHYINFO_ERR_IMR_V1_SET;
};

/// `enable_imr_be`.
fn interrupts<I: AxIo + ?Sized>(
    io: &mut I,
    band: u32,
    table: &[(u32, u32, u32)],
) -> Result<(), AxError> {
    for &(reg, clear, set) in table {
        update32(io, at(band, reg), clear, &[], set)?;
    }
    Ok(())
}

/// `band1_enable_be`.
fn band1_enable<I: AxIo + ?Sized>(io: &mut I, cut: u8) -> Result<(), AxError> {
    // tx_idle_poll_band_be(RTW89_MAC_0).
    let idle = poll_sample_atomic(
        io,
        30,
        66_000,
        false,
        |io| io.read8(R_BE_PTCL_TX_CTN_SEL),
        |value| u32::from(value) & B_BE_PTCL_BUSY == 0,
    )?;
    if !matches!(idle, Polled::Met(_)) {
        return Err(AxError::Mac("band 0 did not stop transmitting"));
    }
    // rtw89_mac_dle_quota_change: band 0's TX and RX quotas are taken up.
    quotas(io, &RUN, 0)?;
    for quota in [PLE_QTAID_B0_TXPL, PLE_QTAID_CMAC0_RX] {
        field32(io, R_BE_PLE_BUFMGN_CTL, B_BE_PLE_AVAL_UPD_QTAID_MASK, quota)?;
        set32(io, R_BE_PLE_BUFMGN_CTL, B_BE_PLE_AVAL_UPD_REQ)?;
        poll32(io, R_BE_PLE_BUFMGN_CTL, B_BE_PLE_AVAL_UPD_REQ, 0, 1, 2_000)?;
    }
    preload(io, 1)?;
    cmac_enable(io, 1)?;
    cmac_init(io, 1, cut)?;
    set32(
        io,
        R_BE_FEN_RST_ENABLE,
        B_BE_FEN_BB1PLAT_RSTB | B_BE_FEN_BB1_IP_RSTN,
    )?;
    interrupts(io, 1, &CMAC_INTERRUPTS)
}

/// `trx_init_be`, for a chip of cut `cut`. `notify` sends
/// `rtw89_fw_h2c_notify_dbcc(true)`, the one command in the middle of it.
pub fn trx_init<I: AxIo + ?Sized>(
    io: &mut I,
    cut: u8,
    notify: &mut dyn FnMut(&mut I) -> Result<(), AxError>,
) -> Result<(), AxError> {
    dmac_init(io)?;
    cmac_init(io, 0, cut)?;
    band1_enable(io, cut)?;
    notify(io)?;
    interrupts(io, 0, &DMAC_INTERRUPTS)?;
    interrupts(io, 0, &CMAC_INTERRUPTS)?;
    io.write32(
        R_BE_DMAC_ERR_IMR,
        DMAC_ERR_IMR_EN & !B_BE_DMAC_NOTX_ERR_INT_EN,
    )?;
    io.write32(R_BE_CMAC_ERR_IMR, CMAC0_ERR_IMR_EN)?;
    io.write32(R_BE_CMAC_ERR_IMR_C1, CMAC1_ERR_IMR_EN)?;
    // set_host_rpr_be: RTW89_RPR_MODE_POH is 0.
    field32(io, R_BE_WDRLS_CFG, B_BE_WDRLS_MODE_MASK, 0)?;
    field32(
        io,
        R_BE_RLSRPT0_CFG0,
        B_BE_RLSRPT0_QID_MASK,
        WDRLS_DEST_QID_POH,
    )?;
    let reasons = S_BE_WDRLS_FLTR_TXOK
        | S_BE_WDRLS_FLTR_RTYLMT
        | S_BE_WDRLS_FLTR_LIFTIM
        | S_BE_WDRLS_FLTR_MACID;
    update32(
        io,
        R_BE_RLSRPT0_CFG1,
        0,
        &[
            (B_BE_RLSRPT0_FLTR_MAP_MASK, reasons),
            (B_BE_RLSRPT0_AGGNUM_MASK, 30),
            (B_BE_RLSRPT0_TO_MASK, 255),
        ],
        0,
    )?;
    clear32(io, R_BE_RSP_CHK_SIG, B_BE_RSP_STATIC_RTS_CHK_SERV_BW_EN)
}
