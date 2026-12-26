// SPDX-License-Identifier: GPL-2.0 OR BSD-3-Clause
// Copyright(c) 2019-2023  Realtek Corporation
//! The registers, fields and values the RTL8922AE's steps name, each computed
//! from the pinned rtw89 header line it cites rather than typed by hand.

/// `reg.h:8183`.
pub const ADDR_CAM_SERCH_RANGE: u32 = 0x7f;
/// `pci.h:29`.
pub const ADDR_SEL_MASK: u32 = 0x3f0;
/// `pci.h:30`.
pub const ADDR_SEL_VAL: u32 = 0x3c;
/// `reg.h:7121`.
pub const AMPDU_MAX_TIME: u32 = 0x9e;
/// `pci.h:18`.
pub const BAC_OOBS_SEL: u32 = 0x10;
/// `pci.h:27`.
pub const BAC_RX_TEST_EN: u32 = 0x40;
/// `reg.h:6793`.
pub const BCN_IFS_25US: u32 = 0x19;
/// `pci.h:983`.
pub const BE_MIT0_TMR_UNIT_1MS: u32 = 0x0;
/// `txrx.h:524`.
pub const BE_RXD_A1_MATCH: u32 = 0x400;
/// `txrx.h:525`.
pub const BE_RXD_AMPDU: u32 = 0x800;
/// `txrx.h:545`.
pub const BE_RXD_BW_MASK: u32 = 0x7000;
/// `txrx.h:520`.
pub const BE_RXD_CRC32_ERR: u32 = 0x40;
/// `txrx.h:492`.
pub const BE_RXD_DRV_INFO_SZ_MASK: u32 = 0xc0000;
/// `txrx.h:493`.
pub const BE_RXD_HDR_CNV_SZ_MASK: u32 = 0x300000;
/// `txrx.h:522`.
pub const BE_RXD_HW_DEC: u32 = 0x100;
/// `txrx.h:521`.
pub const BE_RXD_ICV_ERR: u32 = 0x80;
/// `txrx.h:497`.
pub const BE_RXD_LONG_RXD: u32 = 0x80000000;
/// `txrx.h:506`.
pub const BE_RXD_MAC_ID_MASK: u32 = 0xff;
/// `txrx.h:494`.
pub const BE_RXD_PHY_RPT_SZ_MASK: u32 = 0xc00000;
/// `txrx.h:592`.
pub const BE_RXD_PHY_RSSI: u32 = 0xfff;
/// `txrx.h:544`.
pub const BE_RXD_PPDU_CNT_MASK: u32 = 0x700;
/// `txrx.h:543`.
pub const BE_RXD_PPDU_TYPE_MASK: u32 = 0xff;
/// `txrx.h:490`.
pub const BE_RXD_RPKT_LEN_MASK: u32 = 0x3fff;
/// `txrx.h:495`.
pub const BE_RXD_RPKT_TYPE_MASK: u32 = 0x3f000000;
/// `txrx.h:548`.
pub const BE_RXD_RX_DATARATE_MASK: u32 = 0xfff00000;
/// `txrx.h:546`.
pub const BE_RXD_RX_GI_LTF_MASK: u32 = 0x70000;
/// `txrx.h:517`.
pub const BE_RXD_SEC_TYPE_MASK: u32 = 0xf;
/// `txrx.h:491`.
pub const BE_RXD_SHIFT_MASK: u32 = 0xc000;
/// `txrx.h:523`.
pub const BE_RXD_SW_DEC: u32 = 0x200;
/// `txrx.h:508`.
pub const BE_RXD_TYPE_MASK: u32 = 0xc00;
/// `reg.h:6610`.
pub const BE_WMAC_RFMOD_20M: u32 = 0x0;
/// `reg.h:129`.
pub const BIT_WAKE_CTRL_V1: u32 = 0x800000;
/// `reg.h:3669`.
pub const BTC_BREAK_PARAM: u32 = 0xf0ffffff;
/// `coex.h:62`.
pub const BTC_BT_RX_GROUP: u32 = 0x3;
/// `coex.h:60`.
pub const BTC_BT_SS_GROUP: u32 = 0x0;
/// `coex.h:61`.
pub const BTC_BT_TX_GROUP: u32 = 0x2;
/// `reg.h:9026`.
pub const B_ADC_FIFO_EN_V1: u32 = 0xff000000;
/// `reg.h:9337`.
pub const B_AFEDAC0: u32 = 0xf8000000;
/// `reg.h:9339`.
pub const B_AFEDAC1: u32 = 0x7;
/// `reg.h:9968`.
pub const B_ANT_BT_SHARE: u32 = 0x10000;
/// `reg.h:9971`.
pub const B_ANT_RX_SG0: u32 = 0xf;
/// `reg.h:1099`.
pub const B_AX_GRP: u32 = 0x80000000;
/// `reg.h:1097`.
pub const B_AX_MAX_PG_MASK: u32 = 0x1fff0000;
/// `reg.h:1098`.
pub const B_AX_MIN_PG_MASK: u32 = 0x1fff;
/// `reg.h:1135`.
pub const B_AX_PUBPG_G0_MASK: u32 = 0x1fff;
/// `reg.h:1134`.
pub const B_AX_PUBPG_G1_MASK: u32 = 0x1fff0000;
/// `reg.h:157`.
pub const B_AX_TOGGLE: u32 = 0x80000000;
/// `reg.h:9994`.
pub const B_BEDGE_CFG: u32 = 0x3;
/// `reg.h:7914`.
pub const B_BE_ACK_BA_EHT_LEG_PUNC_CHK_EDCCA: u32 = 0x2;
/// `reg.h:7894`.
pub const B_BE_ACK_BA_RESP_HE_CHK_EDCCA: u32 = 0x2;
/// `reg.h:7872`.
pub const B_BE_ACK_BA_RESP_LEGACY_CHK_EDCCA: u32 = 0x2;
/// `reg.h:6440`.
pub const B_BE_ADDRSRCH_EN: u32 = 0x2;
/// `reg.h:8187`.
pub const B_BE_ADDR_CAM_CLR: u32 = 0x100;
/// `reg.h:8190`.
pub const B_BE_ADDR_CAM_EN: u32 = 0x1;
/// `reg.h:8182`.
pub const B_BE_ADDR_CAM_RANGE_MASK: u32 = 0xff0000;
/// `reg.h:3848`.
pub const B_BE_AFSM_PCIE_SUS_EN: u32 = 0x1000;
/// `reg.h:3849`.
pub const B_BE_AFSM_WLSUS_EN: u32 = 0x800;
/// `reg.h:7120`.
pub const B_BE_AMPDU_MAX_TIME_MASK: u32 = 0xff000000;
/// `reg.h:3845`.
pub const B_BE_APDM_HPDN: u32 = 0x8000;
/// `reg.h:3851`.
pub const B_BE_APFM_OFFMAC: u32 = 0x200;
/// `reg.h:3850`.
pub const B_BE_APFM_SWLPS: u32 = 0x400;
/// `reg.h:3852`.
pub const B_BE_APFN_ONMAC: u32 = 0x100;
/// `reg.h:5977`.
pub const B_BE_APPEND_FCS: u32 = 0x1;
/// `reg.h:6056`.
pub const B_BE_APPEND_ICV: u32 = 0x2;
/// `reg.h:6057`.
pub const B_BE_APPEND_MIC: u32 = 0x1;
/// `reg.h:8217`.
pub const B_BE_APP_PLCP_HDR_RPT: u32 = 0x8;
/// `reg.h:8218`.
pub const B_BE_APP_RX_CNT_RPT: u32 = 0x4;
/// `reg.h:8163`.
pub const B_BE_A_A1_MATCH: u32 = 0x2;
/// `reg.h:8162`.
pub const B_BE_A_BC: u32 = 0x4;
/// `reg.h:8159`.
pub const B_BE_A_BC_CAM_MATCH: u32 = 0x20;
/// `reg.h:8161`.
pub const B_BE_A_MC: u32 = 0x8;
/// `reg.h:8160`.
pub const B_BE_A_UC_CAM_MATCH: u32 = 0x10;
/// `reg.h:6110`.
pub const B_BE_B0_PRELD_CAM_G0ENTNUM_MASK: u32 = 0x1f;
/// `reg.h:6107`.
pub const B_BE_B0_PRELD_CAM_G1ENTNUM_MASK: u32 = 0x1f00;
/// `reg.h:6105`.
pub const B_BE_B0_PRELD_FEN: u32 = 0x80000000;
/// `reg.h:6117`.
pub const B_BE_B0_PRELD_NXT_RSVMINSZ_MASK: u32 = 0xff;
/// `reg.h:6116`.
pub const B_BE_B0_PRELD_NXT_TXENDWIN_MASK: u32 = 0xf00;
/// `reg.h:6106`.
pub const B_BE_B0_PRELD_USEMAXSZ_MASK: u32 = 0x3ff0000;
/// `reg.h:8203`.
pub const B_BE_BACAM_RST_MASK: u32 = 0x3;
/// `reg.h:6239`.
pub const B_BE_BAND1_TRIG_EN: u32 = 0x200;
/// `reg.h:7162`.
pub const B_BE_BAND_MODE: u32 = 0x10;
/// `reg.h:6229`.
pub const B_BE_BAND_TRIG_EN: u32 = 0x10000000;
/// `reg.h:4538`.
pub const B_BE_BBMCU0_FWDL_EN: u32 = 0x800;
/// `reg.h:5827`.
pub const B_BE_BBRPT_CHINFO_ERR_IMR_CLR: u32 = 0x3;
/// `reg.h:5829`.
pub const B_BE_BBRPT_CHINFO_ERR_IMR_SET: u32 = 0x3;
/// `reg.h:5820`.
pub const B_BE_BBRPT_COM_ERR_IMR_CLR: u32 = 0x3;
/// `reg.h:5822`.
pub const B_BE_BBRPT_COM_ERR_IMR_SET: u32 = 0x1;
/// `reg.h:5834`.
pub const B_BE_BBRPT_DFS_ERR_IMR_CLR: u32 = 0x1;
/// `reg.h:5835`.
pub const B_BE_BBRPT_DFS_ERR_IMR_SET: u32 = 0x1;
/// `reg.h:4889`.
pub const B_BE_BBRPT_EN: u32 = 0x20000;
/// `reg.h:6792`.
pub const B_BE_BCNQ_AIFS_MASK: u32 = 0xff0000;
/// `reg.h:6791`.
pub const B_BE_BCNQ_CW_MASK: u32 = 0xff000000;
/// `reg.h:6044`.
pub const B_BE_BC_DEC: u32 = 0x4;
/// `reg.h:6041`.
pub const B_BE_BMC_MGNT_DEC: u32 = 0x20;
/// `reg.h:7140`.
pub const B_BE_BMC_NAV_PROTECT: u32 = 0x4000000;
/// `reg.h:4010`.
pub const B_BE_BOOT_MODE: u32 = 0x80000;
/// `reg.h:4153`.
pub const B_BE_BOOT_RDY0: u32 = 0x4;
/// `reg.h:4148`.
pub const B_BE_BOOT_RDY1: u32 = 0x400;
/// `reg.h:4548`.
pub const B_BE_BOOT_REASON_MASK: u32 = 0x7;
/// `reg.h:6441`.
pub const B_BE_BTCOEX_EN: u32 = 0x1;
/// `reg.h:4043`.
pub const B_BE_BT_DISN_EN: u32 = 0x10000;
/// `reg.h:8101`.
pub const B_BE_BUSY_CHKSN: u32 = 0x8000;
/// `reg.h:8469`.
pub const B_BE_C0_TXPWR_IMR_CLR: u32 = 0x1;
/// `reg.h:8470`.
pub const B_BE_C0_TXPWR_IMR_SET: u32 = 0x1;
/// `reg.h:5997`.
pub const B_BE_CA_CHK_ADDRCAM_EN: u32 = 0x20000000;
/// `reg.h:8134`.
pub const B_BE_CCK_CRC_CHK: u32 = 0x1;
/// `reg.h:8133`.
pub const B_BE_CCK_SIG_CHK: u32 = 0x2;
/// `reg.h:6285`.
pub const B_BE_CFG_WD_PERIOD_ACTIVE_MASK: u32 = 0xf000000;
/// `reg.h:6284`.
pub const B_BE_CFG_WD_PERIOD_IDLE_MASK: u32 = 0xf0000000;
/// `reg.h:7165`.
pub const B_BE_CHECK_CCK_EN: u32 = 0x1;
/// `reg.h:5857`.
pub const B_BE_CH_INFO_DBGFLAG_IMR_CLR: u32 = 0xf0f;
/// `reg.h:5865`.
pub const B_BE_CH_INFO_DBGFLAG_IMR_SET: u32 = 0x0;
/// `reg.h:6601`.
pub const B_BE_CK_EN_SET: u32 = 0x400001ff;
/// `reg.h:6038`.
pub const B_BE_CLK_EN_CGCMP: u32 = 0x400;
/// `reg.h:6039`.
pub const B_BE_CLK_EN_WAPI: u32 = 0x200;
/// `reg.h:6040`.
pub const B_BE_CLK_EN_WEP_TKIP: u32 = 0x100;
/// `pci.h:1060`.
pub const B_BE_CLR_ALL_IDX_MASK: u32 = 0x7fff;
/// `pci.h:1078`.
pub const B_BE_CLR_RPQ0_IDX: u32 = 0x2;
/// `pci.h:1079`.
pub const B_BE_CLR_RXQ0_IDX: u32 = 0x1;
/// `reg.h:4145`.
pub const B_BE_CMAC0_FEN: u32 = 0x10000;
/// `reg.h:4144`.
pub const B_BE_CMAC1_FEN: u32 = 0x20000;
/// `reg.h:6576`.
pub const B_BE_CMAC_DMA_EN: u32 = 0x10;
/// `reg.h:6558`.
pub const B_BE_CMAC_EN: u32 = 0x40000000;
/// `pci.h:315`.
pub const B_BE_CMAC_EXIT_L1_EN: u32 = 0x80;
/// `reg.h:6581`.
pub const B_BE_CMAC_FUNC_EN_SET: u32 = 0xf00001ff;
/// `reg.h:6560`.
pub const B_BE_CMAC_RXEN: u32 = 0x10000000;
/// `reg.h:6435`.
pub const B_BE_CMAC_SHARE_EN: u32 = 0x40000000;
/// `reg.h:6559`.
pub const B_BE_CMAC_TXEN: u32 = 0x20000000;
/// `reg.h:7078`.
pub const B_BE_CMAC_TX_MODE_0: u32 = 0x1;
/// `reg.h:7077`.
pub const B_BE_CMAC_TX_MODE_1: u32 = 0x2;
/// `reg.h:3883`.
pub const B_BE_CPHY_AUXCLK_OP: u32 = 0x100000;
/// `reg.h:3880`.
pub const B_BE_CPHY_POWER_READY_CHK: u32 = 0x1000000;
/// `reg.h:5938`.
pub const B_BE_CPUIO_ERR_IMR_CLR: u32 = 0x1111;
/// `reg.h:5942`.
pub const B_BE_CPUIO_ERR_IMR_SET: u32 = 0x1111;
/// `reg.h:3857`.
pub const B_BE_CPU_CLK_EN: u32 = 0x4000;
/// `reg.h:8322`.
pub const B_BE_CSI_RESERVED_PAGE_NUM_MASK: u32 = 0xfff0000;
/// `reg.h:8323`.
pub const B_BE_CSI_RESERVED_START_PAGE_MASK: u32 = 0xfff;
/// `reg.h:6881`.
pub const B_BE_CTN_TXEN_ALL_MASK: u32 = 0x3ffff;
/// `reg.h:4708`.
pub const B_BE_DCPU_PLATFORM_EN: u32 = 0x1;
/// `reg.h:4888`.
pub const B_BE_DISPATCHER_EN: u32 = 0x40000;
/// `reg.h:5394`.
pub const B_BE_DISP_CPU_IMR_CLR: u32 = 0x7d7bff7d;
/// `reg.h:5420`.
pub const B_BE_DISP_CPU_IMR_SET: u32 = 0x3479387d;
/// `reg.h:5315`.
pub const B_BE_DISP_HOST_IMR_CLR: u32 = 0xff57ffff;
/// `reg.h:5344`.
pub const B_BE_DISP_HOST_IMR_SET: u32 = 0xcc13e579;
/// `reg.h:5246`.
pub const B_BE_DISP_OTHER_IMR_CLR: u32 = 0xffffdfdf;
/// `reg.h:5276`.
pub const B_BE_DISP_OTHER_IMR_SET: u32 = 0x3f000000;
/// `reg.h:4189`.
pub const B_BE_DIS_WLBT_LPSEN_LOPC: u32 = 0x2;
/// `reg.h:3842`.
pub const B_BE_DIS_WLBT_PDNSUSEN_SOPC: u32 = 0x40000;
/// `reg.h:4887`.
pub const B_BE_DLE_CPUIO_EN: u32 = 0x80000;
/// `reg.h:4896`.
pub const B_BE_DLE_DATACPUIO_EN: u32 = 0x100;
/// `reg.h:4907`.
pub const B_BE_DLE_PLE_CLK_EN: u32 = 0x800000;
/// `reg.h:4883`.
pub const B_BE_DLE_PLE_EN: u32 = 0x800000;
/// `reg.h:4904`.
pub const B_BE_DLE_WDE_CLK_EN: u32 = 0x4000000;
/// `reg.h:4880`.
pub const B_BE_DLE_WDE_EN: u32 = 0x4000000;
/// `reg.h:4545`.
pub const B_BE_DLFW_PATH_RDY: u32 = 0x1;
/// `reg.h:4948`.
pub const B_BE_DMAC_ADDR_MODE: u32 = 0x1000;
/// `reg.h:4960`.
pub const B_BE_DMAC_BB_PHY0_MASK: u32 = 0xffff;
/// `reg.h:4959`.
pub const B_BE_DMAC_BB_PHY1_MASK: u32 = 0xffff0000;
/// `reg.h:4877`.
pub const B_BE_DMAC_FUNC_EN: u32 = 0x20000000;
/// `reg.h:4893`.
pub const B_BE_DMAC_MLO_EN: u32 = 0x800;
/// `reg.h:5080`.
pub const B_BE_DMAC_NOTX_ERR_INT_EN: u32 = 0x200000;
/// `reg.h:4885`.
pub const B_BE_DMAC_TBL_EN: u32 = 0x200000;
/// `reg.h:6293`.
pub const B_BE_DMA_MODE_MASK: u32 = 0x700;
/// `reg.h:8248`.
pub const B_BE_DRV_INFO_PHYRPT_EN: u32 = 0x1;
/// `reg.h:4000`.
pub const B_BE_EF_ADDR_MASK: u32 = 0xffff;
/// `reg.h:4238`.
pub const B_BE_EF_BURST: u32 = 0x80000;
/// `reg.h:3998`.
pub const B_BE_EF_RDY: u32 = 0x20000000;
/// `reg.h:7634`.
pub const B_BE_EHT_HE_PPDU_2XLTF_ZLD_USTIMER_MASK: u32 = 0x1f0000;
/// `reg.h:7633`.
pub const B_BE_EHT_HE_PPDU_4XLTF_ZLD_USTIMER_MASK: u32 = 0x1f000000;
/// `reg.h:4819`.
pub const B_BE_ENABLE_LTR_CTL_DECISION: u32 = 0x80000000;
/// `reg.h:3844`.
pub const B_BE_EN_WLON: u32 = 0x10000;
/// `reg.h:4150`.
pub const B_BE_FEN_BB1PLAT_RSTB: u32 = 0x100;
/// `reg.h:4149`.
pub const B_BE_FEN_BB1_IP_RSTN: u32 = 0x200;
/// `reg.h:4155`.
pub const B_BE_FEN_BBPLAT_RSTB: u32 = 0x1;
/// `reg.h:4154`.
pub const B_BE_FEN_BB_IP_RSTN: u32 = 0x2;
/// `reg.h:4187`.
pub const B_BE_FORCE_LEAVE_LPS: u32 = 0x8;
/// `reg.h:8408`.
pub const B_BE_FORCE_PWR_BY_RATE_EN: u32 = 0x80000;
/// `reg.h:8409`.
pub const B_BE_FORCE_PWR_BY_RATE_VAL: u32 = 0x1ff00000;
/// `reg.h:4417`.
pub const B_BE_FS_GPIOA_INT: u32 = 0x400;
/// `reg.h:4384`.
pub const B_BE_FS_GPIOA_INT_EN: u32 = 0x400;
/// `reg.h:7673`.
pub const B_BE_FTM_RRSR_RATE_EN_MASK: u32 = 0x1f000000;
/// `reg.h:5992`.
pub const B_BE_FWD_PPDU_STAT_MASK: u32 = 0xff;
/// `reg.h:5460`.
pub const B_BE_FWD_WLAN_CPU_TYPE_0_CTL_MASK: u32 = 0x30;
/// `reg.h:5462`.
pub const B_BE_FWD_WLAN_CPU_TYPE_0_DATA_MASK: u32 = 0x3;
/// `reg.h:5461`.
pub const B_BE_FWD_WLAN_CPU_TYPE_0_MNG_MASK: u32 = 0xc;
/// `reg.h:5459`.
pub const B_BE_FWD_WLAN_CPU_TYPE_1_MASK: u32 = 0xc0;
/// `reg.h:6411`.
pub const B_BE_G0_USE_PG_MASK: u32 = 0x1fff;
/// `reg.h:6410`.
pub const B_BE_G1_USE_PG_MASK: u32 = 0x1fff0000;
/// `reg.h:6475`.
pub const B_BE_GNT_BT_BB0_SWCTRL: u32 = 0x10;
/// `reg.h:6474`.
pub const B_BE_GNT_BT_BB0_VAL: u32 = 0x20;
/// `reg.h:6471`.
pub const B_BE_GNT_BT_BB1_SWCTRL: u32 = 0x100;
/// `reg.h:6470`.
pub const B_BE_GNT_BT_BB1_VAL: u32 = 0x200;
/// `reg.h:6463`.
pub const B_BE_GNT_BT_RX_BB0_SWCTRL: u32 = 0x10000;
/// `reg.h:6462`.
pub const B_BE_GNT_BT_RX_BB0_VAL: u32 = 0x20000;
/// `reg.h:6459`.
pub const B_BE_GNT_BT_RX_BB1_SWCTRL: u32 = 0x100000;
/// `reg.h:6458`.
pub const B_BE_GNT_BT_RX_BB1_VAL: u32 = 0x200000;
/// `reg.h:6465`.
pub const B_BE_GNT_BT_TX_BB0_SWCTRL: u32 = 0x4000;
/// `reg.h:6464`.
pub const B_BE_GNT_BT_TX_BB0_VAL: u32 = 0x8000;
/// `reg.h:6461`.
pub const B_BE_GNT_BT_TX_BB1_SWCTRL: u32 = 0x40000;
/// `reg.h:6460`.
pub const B_BE_GNT_BT_TX_BB1_VAL: u32 = 0x80000;
/// `reg.h:6477`.
pub const B_BE_GNT_WL_BB0_SWCTRL: u32 = 0x4;
/// `reg.h:6476`.
pub const B_BE_GNT_WL_BB0_VAL: u32 = 0x8;
/// `reg.h:6473`.
pub const B_BE_GNT_WL_BB1_SWCTRL: u32 = 0x40;
/// `reg.h:6472`.
pub const B_BE_GNT_WL_BB1_VAL: u32 = 0x80;
/// `reg.h:6479`.
pub const B_BE_GNT_WL_BB_PWR_SWCTRL: u32 = 0x1;
/// `reg.h:6478`.
pub const B_BE_GNT_WL_BB_PWR_VAL: u32 = 0x2;
/// `reg.h:6467`.
pub const B_BE_GNT_WL_RX_SWCTRL: u32 = 0x1000;
/// `reg.h:6466`.
pub const B_BE_GNT_WL_RX_VAL: u32 = 0x2000;
/// `reg.h:6469`.
pub const B_BE_GNT_WL_TX_SWCTRL: u32 = 0x400;
/// `reg.h:6468`.
pub const B_BE_GNT_WL_TX_VAL: u32 = 0x800;
/// `reg.h:4544`.
pub const B_BE_H2C_PATH_RDY: u32 = 0x2;
/// `reg.h:4507`.
pub const B_BE_HALT_C2H_INT: u32 = 0x200000;
/// `reg.h:4086`.
pub const B_BE_HAXIDMA_BACKUP_RESTORE_ST: u32 = 0x4000000;
/// `reg.h:4087`.
pub const B_BE_HAXIDMA_IO_EN: u32 = 0x1000000;
/// `reg.h:4085`.
pub const B_BE_HAXIDMA_IO_ST: u32 = 0x8000000;
/// `reg.h:6347`.
pub const B_BE_HAXI_IDCT_MSK_CLR: u32 = 0xfb;
/// `reg.h:6354`.
pub const B_BE_HAXI_IDCT_MSK_SET: u32 = 0xfb;
/// `reg.h:6336`.
pub const B_BE_HAXI_MST_WDT_TIMEOUT_SEL_MASK: u32 = 0x1f;
/// `reg.h:6380`.
pub const B_BE_HCI_FC_CH12_EN: u32 = 0x8;
/// `reg.h:6376`.
pub const B_BE_HCI_FC_CH12_FULL_COND_MASK: u32 = 0xc00;
/// `reg.h:6382`.
pub const B_BE_HCI_FC_EN: u32 = 0x1;
/// `reg.h:6381`.
pub const B_BE_HCI_FC_MODE_MASK: u32 = 0x6;
/// `reg.h:6379`.
pub const B_BE_HCI_FC_WD_FULL_COND_MASK: u32 = 0x30;
/// `reg.h:6378`.
pub const B_BE_HCI_FC_WP_CH07_FULL_COND_MASK: u32 = 0xc0;
/// `reg.h:6377`.
pub const B_BE_HCI_FC_WP_CH811_FULL_COND_MASK: u32 = 0x300;
/// `reg.h:4864`.
pub const B_BE_HCI_RXDMA_EN: u32 = 0x2;
/// `reg.h:4865`.
pub const B_BE_HCI_TXDMA_EN: u32 = 0x1;
/// `reg.h:4084`.
pub const B_BE_HCI_WLAN_IO_EN: u32 = 0x10000000;
/// `reg.h:4083`.
pub const B_BE_HCI_WLAN_IO_ST: u32 = 0x80000000;
/// `reg.h:6011`.
pub const B_BE_HC_ADDR_HIT_EN: u32 = 0x8;
/// `reg.h:8108`.
pub const B_BE_HDR_CNV_SZ_MASK: u32 = 0xc0;
/// `reg.h:6925`.
pub const B_BE_HE_CTN_CHK_BASIC_NAV: u32 = 0x2000;
/// `reg.h:6936`.
pub const B_BE_HE_CTN_CHK_CCA_BITMAP: u32 = 0x4;
/// `reg.h:6938`.
pub const B_BE_HE_CTN_CHK_CCA_P20: u32 = 0x1;
/// `reg.h:6935`.
pub const B_BE_HE_CTN_CHK_EDCCA_BITMAP: u32 = 0x8;
/// `reg.h:6937`.
pub const B_BE_HE_CTN_CHK_EDCCA_P20: u32 = 0x2;
/// `reg.h:6924`.
pub const B_BE_HE_CTN_CHK_INTRA_NAV: u32 = 0x4000;
/// `reg.h:6926`.
pub const B_BE_HE_CTN_CHK_NO_GNT_WL: u32 = 0x1000;
/// `reg.h:6923`.
pub const B_BE_HE_CTN_CHK_TX_NAV: u32 = 0x8000;
/// `reg.h:6916`.
pub const B_BE_HE_SIFS_CHK_EDCCA_BITMAP: u32 = 0x8;
/// `reg.h:6918`.
pub const B_BE_HE_SIFS_CHK_EDCCA_P20: u32 = 0x2;
/// `reg.h:6907`.
pub const B_BE_HE_SIFS_CHK_NO_GNT_WL: u32 = 0x1000;
/// `reg.h:8128`.
pub const B_BE_HE_SIGB_CRC_CHK: u32 = 0x40;
/// `reg.h:4158`.
pub const B_BE_HOLD_AFTER_RESET: u32 = 0x800;
/// `reg.h:7152`.
pub const B_BE_HW_CTS2SELF_EN: u32 = 0x10000;
/// `reg.h:7150`.
pub const B_BE_HW_CTS2SELF_PKT_LEN_TH_MASK: u32 = 0xff000000;
/// `reg.h:7151`.
pub const B_BE_HW_CTS2SELF_PKT_LEN_TH_TWW_MASK: u32 = 0xfc0000;
/// `reg.h:4892`.
pub const B_BE_H_AXIDMA_EN: u32 = 0x4000;
/// `reg.h:6253`.
pub const B_BE_INTERRUPT_MASK_REG_CLR: u32 = 0x7;
/// `reg.h:6256`.
pub const B_BE_INTERRUPT_MASK_REG_SET: u32 = 0x7;
/// `reg.h:3819`.
pub const B_BE_ISO_EB2CORE: u32 = 0x100;
/// `reg.h:5839`.
pub const B_BE_LA_ERRFLAG_IMR_CLR: u32 = 0x1;
/// `reg.h:5840`.
pub const B_BE_LA_ERRFLAG_IMR_SET: u32 = 0x1;
/// `reg.h:4207`.
pub const B_BE_LPSROP_CMAC0: u32 = 0x1000;
/// `reg.h:4206`.
pub const B_BE_LPSROP_CMAC1: u32 = 0x2000;
/// `reg.h:8132`.
pub const B_BE_LSIG_PARITY_CHK_EN: u32 = 0x4;
/// `reg.h:4940`.
pub const B_BE_LTR_CMAC0_RX_USE_PG_TH_MASK: u32 = 0xfff;
/// `reg.h:4939`.
pub const B_BE_LTR_CMAC1_RX_USE_PG_TH_MASK: u32 = 0xfff0000;
/// `reg.h:4897`.
pub const B_BE_LTR_CTL_EN: u32 = 0x80;
/// `reg.h:4829`.
pub const B_BE_LTR_EN_PORT_V1_MASK: u32 = 0x70;
/// `reg.h:4832`.
pub const B_BE_LTR_HW_DEC_EN_V1: u32 = 0x10;
/// `reg.h:4926`.
pub const B_BE_LTR_HW_EN: u32 = 0x1;
/// `reg.h:4924`.
pub const B_BE_LTR_IDLE_TIMER_IDX_MASK: u32 = 0x700;
/// `reg.h:4931`.
pub const B_BE_LTR_IDX_ACTIVE_MASK: u32 = 0x3000;
/// `reg.h:4828`.
pub const B_BE_LTR_IDX_DISABLE_V1_MASK: u32 = 0x300;
/// `reg.h:4930`.
pub const B_BE_LTR_IDX_IDLE_MASK: u32 = 0xc000;
/// `reg.h:4833`.
pub const B_BE_LTR_SPACE_IDX_MASK: u32 = 0x3;
/// `reg.h:7689`.
pub const B_BE_MACLBK_EN: u32 = 0x1;
/// `reg.h:7686`.
pub const B_BE_MACLBK_PLCP_DLY_MASK: u32 = 0x1ff00;
/// `reg.h:4876`.
pub const B_BE_MAC_FUNC_EN: u32 = 0x40000000;
/// `reg.h:4890`.
pub const B_BE_MAC_SEC_EN: u32 = 0x10000;
/// `reg.h:6302`.
pub const B_BE_MAX_RXDMA_MASK: u32 = 0xc;
/// `pci.h:1120`.
pub const B_BE_MAX_TAG_NUM_MASK: u32 = 0xf;
/// `reg.h:6303`.
pub const B_BE_MAX_TXDMA_MASK: u32 = 0x3;
/// `reg.h:6043`.
pub const B_BE_MC_DEC: u32 = 0x8;
/// `reg.h:4292`.
pub const B_BE_MEM_BBMCU0_DS_V1: u32 = 0x20000;
/// `reg.h:6200`.
pub const B_BE_MLO_ERR_IDCT_IMR_CLR: u32 = 0xe0000000;
/// `reg.h:6203`.
pub const B_BE_MLO_ERR_IDCT_IMR_SET: u32 = 0xe0000000;
/// `reg.h:6238`.
pub const B_BE_MLO_HW_CHGLINK_EN: u32 = 0x400;
/// `reg.h:6190`.
pub const B_BE_MLO_TABLE_INIT_DONE: u32 = 0x80000000;
/// `reg.h:6192`.
pub const B_BE_MLO_TABLE_REINIT: u32 = 0x800000;
/// `reg.h:6100`.
pub const B_BE_MPDUINFO_B1_BADDR_MASK: u32 = 0x3f;
/// `reg.h:6098`.
pub const B_BE_MPDUINFO_FEN: u32 = 0x80000000;
/// `reg.h:6099`.
pub const B_BE_MPDUINFO_PKTID_MASK: u32 = 0xfff0000;
/// `reg.h:4878`.
pub const B_BE_MPDU_PROC_EN: u32 = 0x10000000;
/// `reg.h:6020`.
pub const B_BE_MPDU_RX_ERR_IMR_CLR: u32 = 0x2;
/// `reg.h:6021`.
pub const B_BE_MPDU_RX_ERR_IMR_SET: u32 = 0x0;
/// `reg.h:5964`.
pub const B_BE_MPDU_TX_ERR_IMR_CLR: u32 = 0x1;
/// `reg.h:5965`.
pub const B_BE_MPDU_TX_ERR_IMR_SET: u32 = 0x0;
/// `reg.h:6828`.
pub const B_BE_NO_GNT_WL_EN: u32 = 0x20;
/// `pci.h:975`.
pub const B_BE_PCIE_DIS_L1_2_CTRL_HCILDO: u32 = 0x1;
/// `reg.h:4066`.
pub const B_BE_PCIE_DIS_L2_RTK_PERST: u32 = 0x4000;
/// `reg.h:4065`.
pub const B_BE_PCIE_DIS_L2__CTRL_LDO_HCI: u32 = 0x8000;
/// `pci.h:307`.
pub const B_BE_PCIE_EN_AUX_CLK: u32 = 0x1;
/// `reg.h:4068`.
pub const B_BE_PCIE_FORCE_IBX_EN: u32 = 0x1000;
/// `pci.h:982`.
pub const B_BE_PCIE_MIT0_RX_TMR_MASK: u32 = 0x30;
/// `reg.h:3881`.
pub const B_BE_PCIE_PRST_DEBUNC_PERIOD_MASK: u32 = 0xc00000;
/// `pci.h:990`.
pub const B_BE_PCIE_RX_MIT0_CNT_MASK: u32 = 0xff000000;
/// `pci.h:992`.
pub const B_BE_PCIE_RX_MIT0_TMR_CNT_MASK: u32 = 0xff00;
/// `reg.h:7783`.
pub const B_BE_PHYINFO_ERR_IMR_V1_CLR: u32 = 0x3f;
/// `reg.h:7789`.
pub const B_BE_PHYINFO_ERR_IMR_V1_SET: u32 = 0x0;
/// `reg.h:6575`.
pub const B_BE_PHYINTF_EN: u32 = 0x20;
/// `reg.h:8109`.
pub const B_BE_PHY_RPT_SZ_MASK: u32 = 0x30;
/// `reg.h:5950`.
pub const B_BE_PKTIN_ERR_IMR_CLR: u32 = 0x3;
/// `reg.h:5952`.
pub const B_BE_PKTIN_ERR_IMR_SET: u32 = 0x3;
/// `reg.h:4884`.
pub const B_BE_PKT_BUF_EN: u32 = 0x400000;
/// `reg.h:4886`.
pub const B_BE_PKT_IN_EN: u32 = 0x100000;
/// `pci.h:1021`.
pub const B_BE_PL1_SER_PL1_EN: u32 = 0x80000000;
/// `pci.h:1023`.
pub const B_BE_PL1_TIMER_UNIT_MASK: u32 = 0xe0000;
/// `reg.h:4168`.
pub const B_BE_PLATFORM_EN: u32 = 0x1;
/// `reg.h:8233`.
pub const B_BE_PLCP_SRC_EN: u32 = 0x1;
/// `reg.h:8302`.
pub const B_BE_PLCP_SU_PSDU_LEN_SRC: u32 = 0x100;
/// `reg.h:5592`.
pub const B_BE_PLE_AVAL_UPD_QTAID_MASK: u32 = 0xf000000;
/// `reg.h:5591`.
pub const B_BE_PLE_AVAL_UPD_REQ: u32 = 0x20000000;
/// `reg.h:5741`.
pub const B_BE_PLE_ERRFLAG1_IMR_CLR: u32 = 0x7000000;
/// `reg.h:5744`.
pub const B_BE_PLE_ERRFLAG1_IMR_SET: u32 = 0x7000000;
/// `reg.h:5624`.
pub const B_BE_PLE_ERR_IMR_CLR: u32 = 0x3fff3fff;
/// `reg.h:5652`.
pub const B_BE_PLE_ERR_IMR_SET: u32 = 0x3fff3fff;
/// `reg.h:5586`.
pub const B_BE_PLE_FREE_PAGE_NUM_MASK: u32 = 0x1fff0000;
/// `reg.h:5588`.
pub const B_BE_PLE_PAGE_SEL_MASK: u32 = 0x3;
/// `reg.h:5682`.
pub const B_BE_PLE_Q0_MAX_SIZE_MASK: u32 = 0xfff0000;
/// `reg.h:5683`.
pub const B_BE_PLE_Q0_MIN_SIZE_MASK: u32 = 0xfff;
/// `reg.h:5730`.
pub const B_BE_PLE_Q12_MAX_SIZE_MASK: u32 = 0xfff0000;
/// `reg.h:5731`.
pub const B_BE_PLE_Q12_MIN_SIZE_MASK: u32 = 0xfff;
/// `reg.h:5587`.
pub const B_BE_PLE_START_BOUND_MASK: u32 = 0x7f00;
/// `reg.h:4894`.
pub const B_BE_PLRLS_EN: u32 = 0x400;
/// `reg.h:6215`.
pub const B_BE_PLRLS_ERR_IMR_CLR: u32 = 0x1;
/// `reg.h:6216`.
pub const B_BE_PLRLS_ERR_IMR_SET: u32 = 0x1;
/// `reg.h:7223`.
pub const B_BE_PLT_EN: u32 = 0x100;
/// `reg.h:3907`.
pub const B_BE_POW_PC_LDO_PORT0: u32 = 0x4;
/// `reg.h:3906`.
pub const B_BE_POW_PC_LDO_PORT1: u32 = 0x8;
/// `reg.h:8215`.
pub const B_BE_PPDU_STAT_RPT_CRC32: u32 = 0x20;
/// `reg.h:8214`.
pub const B_BE_PPDU_STAT_RPT_DMA: u32 = 0x40;
/// `reg.h:8219`.
pub const B_BE_PPDU_STAT_RPT_EN: u32 = 0x1;
/// `reg.h:6802`.
pub const B_BE_PREBKF_TIME_MASK: u32 = 0x1f;
/// `reg.h:6840`.
pub const B_BE_PREBKF_TIME_NONAC_MASK: u32 = 0x1f00;
/// `reg.h:6387`.
pub const B_BE_PREC_PAGE_CH011_V1_MASK: u32 = 0x3f;
/// `reg.h:6385`.
pub const B_BE_PREC_PAGE_CH12_V1_MASK: u32 = 0x3f0000;
/// `reg.h:6631`.
pub const B_BE_PRI20_BITMAP_MASK: u32 = 0xffff0000;
/// `reg.h:3846`.
pub const B_BE_PSUS_OFF_CAPC_EN: u32 = 0x4000;
/// `reg.h:6577`.
pub const B_BE_PTCLTOP_EN: u32 = 0x8;
/// `reg.h:7338`.
pub const B_BE_PTCL_BUSY: u32 = 0x80;
/// `reg.h:7256`.
pub const B_BE_PTCL_IMR0_CLR: u32 = 0x80000003;
/// `reg.h:7259`.
pub const B_BE_PTCL_IMR0_SET: u32 = 0x80000003;
/// `reg.h:7287`.
pub const B_BE_PTCL_IMR1_CLR: u32 = 0x7fc07f00;
/// `reg.h:7303`.
pub const B_BE_PTCL_IMR1_SET: u32 = 0x8000000;
/// `reg.h:7248`.
pub const B_BE_PTCL_IMR_2_CLR: u32 = 0x1;
/// `reg.h:7249`.
pub const B_BE_PTCL_IMR_2_SET: u32 = 0x0;
/// `reg.h:7076`.
pub const B_BE_PTCL_TRIGGER_SS_EN_0: u32 = 0x4;
/// `reg.h:7075`.
pub const B_BE_PTCL_TRIGGER_SS_EN_1: u32 = 0x8;
/// `reg.h:7074`.
pub const B_BE_PTCL_TRIGGER_SS_EN_UL: u32 = 0x10;
/// `reg.h:7332`.
pub const B_BE_PTCL_TX_ARB_TO_MODE: u32 = 0x40;
/// `reg.h:7333`.
pub const B_BE_PTCL_TX_ARB_TO_THR_MASK: u32 = 0x3f;
/// `reg.h:6407`.
pub const B_BE_PUBPG_ALL_MASK: u32 = 0x1fff;
/// `reg.h:6414`.
pub const B_BE_PUB_AVAL_PG_MASK: u32 = 0x1fff;
/// `reg.h:3812`.
pub const B_BE_PWC_EV2EF_B: u32 = 0x8000;
/// `reg.h:3813`.
pub const B_BE_PWC_EV2EF_S: u32 = 0x4000;
/// `reg.h:8437`.
pub const B_BE_PWR_BT_EN: u32 = 0x800000;
/// `reg.h:8440`.
pub const B_BE_PWR_BT_VAL: u32 = 0x1ff;
/// `reg.h:8456`.
pub const B_BE_PWR_BY_RATE_DBW_ON: u32 = 0xc000000;
/// `reg.h:8417`.
pub const B_BE_PWR_CTRL_SEL: u32 = 0x10000;
/// `reg.h:8441`.
pub const B_BE_PWR_FORCE_COEX_ON: u32 = 0x38000000;
/// `reg.h:8404`.
pub const B_BE_PWR_FORCE_LMT_ON: u32 = 0x40;
/// `reg.h:8428`.
pub const B_BE_PWR_FORCE_MACID_ALL: u32 = 0xffe00;
/// `reg.h:8418`.
pub const B_BE_PWR_FORCE_RATE_ON: u32 = 0x20000000;
/// `reg.h:8422`.
pub const B_BE_PWR_FORCE_RU_ENON: u32 = 0x10000000;
/// `reg.h:8421`.
pub const B_BE_PWR_FORCE_RU_ON: u32 = 0x40000;
/// `reg.h:8390`.
pub const B_BE_PWR_LISTEN_PATH_EN: u32 = 0xf0000000;
/// `reg.h:8407`.
pub const B_BE_PWR_OFST_BYRATE_DB: u32 = 0x1ff;
/// `reg.h:8402`.
pub const B_BE_PWR_OFST_LMTBF_DB: u32 = 0x1ff;
/// `reg.h:8400`.
pub const B_BE_PWR_OFST_LMT_DB: u32 = 0xff80000;
/// `reg.h:8420`.
pub const B_BE_PWR_OFST_RULMT_DB: u32 = 0x3fe00;
/// `reg.h:8452`.
pub const B_BE_PWR_OFST_SW_DB: u32 = 0xf000000;
/// `reg.h:8399`.
pub const B_BE_PWR_REF_CTRL_CCK: u32 = 0x7fc00;
/// `reg.h:8398`.
pub const B_BE_PWR_REF_CTRL_OFDM: u32 = 0x3fe;
/// `reg.h:4895`.
pub const B_BE_P_AXIDMA_EN: u32 = 0x200;
/// `reg.h:7114`.
pub const B_BE_QOSNULL_UPD_MUEDCA_EN: u32 = 0x8;
/// `reg.h:3843`.
pub const B_BE_RDY_SYSPWR: u32 = 0x20000;
/// `reg.h:4630`.
pub const B_BE_REG_CK_MON_CK960M_EN: u32 = 0x10000000;
/// `reg.h:6439`.
pub const B_BE_RESPBA_EN: u32 = 0x4;
/// `reg.h:8359`.
pub const B_BE_RESP_IMR_CLR: u32 = 0x1ff7b;
/// `reg.h:8374`.
pub const B_BE_RESP_IMR_SET: u32 = 0x1987b;
/// `reg.h:6573`.
pub const B_BE_RESP_PKTCTL_EN: u32 = 0x80;
/// `reg.h:5815`.
pub const B_BE_RLSRPT0_AGGNUM_MASK: u32 = 0xff;
/// `reg.h:5809`.
pub const B_BE_RLSRPT0_FLTR_MAP_MASK: u32 = 0xf000000;
/// `reg.h:5798`.
pub const B_BE_RLSRPT0_QID_MASK: u32 = 0x3f;
/// `reg.h:5814`.
pub const B_BE_RLSRPT0_TO_MASK: u32 = 0xff0000;
/// `reg.h:6580`.
pub const B_BE_RMAC_EN: u32 = 0x1;
/// `pci.h:1089`.
pub const B_BE_RPQ0_BUSY_V1: u32 = 0x20000;
/// `reg.h:6661`.
pub const B_BE_RRSR_CCK_MASK: u32 = 0xf;
/// `reg.h:6651`.
pub const B_BE_RRSR_HE_MASK: u32 = 0xff000000;
/// `reg.h:6653`.
pub const B_BE_RRSR_HT_MASK: u32 = 0xff00;
/// `reg.h:6654`.
pub const B_BE_RRSR_OFDM_MASK: u32 = 0xff;
/// `reg.h:6659`.
pub const B_BE_RRSR_RATE_EN_MASK: u32 = 0x1f00;
/// `reg.h:6652`.
pub const B_BE_RRSR_VHT_MASK: u32 = 0xff0000;
/// `reg.h:6660`.
pub const B_BE_RSC_MASK: u32 = 0xc0;
/// `reg.h:7640`.
pub const B_BE_RSP_STATIC_RTS_CHK_SERV_BW_EN: u32 = 0x40000000;
/// `pci.h:328`.
pub const B_BE_RTK_ASPM_CTRL_MASK: u32 = 0x30000;
/// `reg.h:7132`.
pub const B_BE_RTS_LEN_TH_MASK: u32 = 0xff;
/// `reg.h:7164`.
pub const B_BE_RTS_LIMIT_IN_OFDM6: u32 = 0x2;
/// `reg.h:7131`.
pub const B_BE_RTS_TXTIME_TH_MASK: u32 = 0xff00;
/// `reg.h:4531`.
pub const B_BE_RUN_ENV_MASK: u32 = 0xc0000000;
/// `reg.h:6300`.
pub const B_BE_RXDMA_EN: u32 = 0x20;
/// `reg.h:7465`.
pub const B_BE_RXDMA_F2PCMDRPT_QUEUE_ID_SW_MASK: u32 = 0xfc0000;
/// `reg.h:7464`.
pub const B_BE_RXDMA_TXRPT_QUEUE_ID_SW_MASK: u32 = 0x7e000000;
/// `pci.h:1090`.
pub const B_BE_RXQ0_BUSY_V1: u32 = 0x10000;
/// `reg.h:6292`.
pub const B_BE_RXQ_RXBD_MODE_MASK: u32 = 0x1800;
/// `reg.h:7709`.
pub const B_BE_RXTRIG_FCSCHK_EN: u32 = 0x100000;
/// `reg.h:8114`.
pub const B_BE_RX_DLK_CCA_TIME_MASK: u32 = 0xff00;
/// `reg.h:8116`.
pub const B_BE_RX_DLK_DATA_TIME_MASK: u32 = 0xf0;
/// `reg.h:8120`.
pub const B_BE_RX_DLK_RST_EN: u32 = 0x2;
/// `reg.h:7415`.
pub const B_BE_RX_ERROR_FLAG_IMR_CLR: u32 = 0x7ffffe00;
/// `reg.h:7437`.
pub const B_BE_RX_ERROR_FLAG_IMR_SET: u32 = 0x7ffffe00;
/// `reg.h:8279`.
pub const B_BE_RX_ERR_IMR_CLR: u32 = 0x3ff;
/// `reg.h:8289`.
pub const B_BE_RX_ERR_IMR_SET: u32 = 0x340;
/// `reg.h:8151`.
pub const B_BE_RX_MPDU_MAX_LEN_MASK: u32 = 0x3f0000;
/// `reg.h:7227`.
pub const B_BE_RX_PLT_GNT_WL: u32 = 0x10;
/// `reg.h:6448`.
pub const B_BE_R_MACID_ACQ_CHK_EN: u32 = 0x1;
/// `reg.h:4236`.
pub const B_BE_R_SYM_AUTOLOAD_WITH_PMC_SEL: u32 = 0x1000000;
/// `reg.h:4143`.
pub const B_BE_R_SYM_ISO_ADDA_P02PP: u32 = 0x100000;
/// `reg.h:4142`.
pub const B_BE_R_SYM_ISO_ADDA_P12PP: u32 = 0x200000;
/// `reg.h:4139`.
pub const B_BE_R_SYM_ISO_CMAC02PP: u32 = 0x1000000;
/// `reg.h:4138`.
pub const B_BE_R_SYM_ISO_CMAC12PP: u32 = 0x2000000;
/// `reg.h:3964`.
pub const B_BE_R_SYM_WLCMAC0_ALL_EN: u32 = 0x1f000000;
/// `reg.h:3990`.
pub const B_BE_R_SYM_WLCMAC1_ALL_EN: u32 = 0x1f;
/// `reg.h:6578`.
pub const B_BE_SCHEDULER_EN: u32 = 0x4;
/// `reg.h:6943`.
pub const B_BE_SCHEDULE_ERR_IMR_CLR: u32 = 0x1;
/// `reg.h:6944`.
pub const B_BE_SCHEDULE_ERR_IMR_SET: u32 = 0x1;
/// `reg.h:6078`.
pub const B_BE_SEC_ERROR_IMR_CLR: u32 = 0x1f;
/// `reg.h:6083`.
pub const B_BE_SEC_ERROR_IMR_SET: u32 = 0x1f;
/// `reg.h:6037`.
pub const B_BE_SEC_PRE_ENQUE_TX: u32 = 0x800;
/// `reg.h:6045`.
pub const B_BE_SEC_RX_DEC: u32 = 0x2;
/// `reg.h:6046`.
pub const B_BE_SEC_TX_ENC: u32 = 0x1;
/// `pci.h:1034`.
pub const B_BE_SER_L1SUB_IMR: u32 = 0x2;
/// `pci.h:1032`.
pub const B_BE_SER_LTSSM_IMR: u32 = 0x8;
/// `pci.h:1030`.
pub const B_BE_SER_PCLKREQ_ACK_MASK: u32 = 0x20;
/// `pci.h:1035`.
pub const B_BE_SER_PMU_IMR: u32 = 0x1;
/// `pci.h:1031`.
pub const B_BE_SER_PM_CLK_MASK: u32 = 0x10;
/// `pci.h:1033`.
pub const B_BE_SER_PM_MASTER_IMR: u32 = 0x4;
/// `reg.h:6289`.
pub const B_BE_SET_BDRAM_BOUND: u32 = 0x10000;
/// `reg.h:6809`.
pub const B_BE_SIFS_MACTXEN_T1_MASK: u32 = 0x7f;
/// `reg.h:6854`.
pub const B_BE_SIFS_MACTXEN_TB_T1_MASK: u32 = 0x7f0000;
/// `reg.h:8131`.
pub const B_BE_SIGA_CRC_CHK: u32 = 0x8;
/// `reg.h:6574`.
pub const B_BE_SIGB_EN: u32 = 0x40;
/// `reg.h:8164`.
pub const B_BE_SNIFFER_MODE: u32 = 0x1;
/// `reg.h:3885`.
pub const B_BE_SOP_OFFPOOBS_PC: u32 = 0x40000;
/// `reg.h:8225`.
pub const B_BE_SR_CTRL_PLCP_EN: u32 = 0x2;
/// `reg.h:8226`.
pub const B_BE_SR_EN: u32 = 0x1;
/// `reg.h:6247`.
pub const B_BE_SS_EN: u32 = 0x1;
/// `reg.h:6226`.
pub const B_BE_SS_INIT_DONE: u32 = 0x80000000;
/// `reg.h:4882`.
pub const B_BE_STA_SCH_EN: u32 = 0x1000000;
/// `reg.h:6298`.
pub const B_BE_STOP_AXI_MST: u32 = 0x80;
/// `reg.h:6309`.
pub const B_BE_STOP_CH12: u32 = 0x1000;
/// `reg.h:6308`.
pub const B_BE_STOP_CH13: u32 = 0x2000;
/// `reg.h:6307`.
pub const B_BE_STOP_CH14: u32 = 0x4000;
/// `reg.h:6306`.
pub const B_BE_STOP_WPDMA: u32 = 0x80000000;
/// `pci.h:344`.
pub const B_BE_SYM_AUX_CLK_SEL: u32 = 0x8000;
/// `reg.h:3913`.
pub const B_BE_SYM_PADPDN_WL_RFC0_1P3: u32 = 0x20;
/// `reg.h:3912`.
pub const B_BE_SYM_PADPDN_WL_RFC1_1P3: u32 = 0x40;
/// `reg.h:3882`.
pub const B_BE_SYM_PRST_DEBUNC_SEL: u32 = 0x200000;
/// `reg.h:4275`.
pub const B_BE_SYSON_DIS_PMCR_BE_WRMSK: u32 = 0x4;
/// `reg.h:6887`.
pub const B_BE_TB_CHK_BASIC_NAV: u32 = 0x2000;
/// `reg.h:6897`.
pub const B_BE_TB_CHK_EDCCA_BITMAP: u32 = 0x8;
/// `reg.h:6888`.
pub const B_BE_TB_CHK_NO_GNT_WL: u32 = 0x1000;
/// `reg.h:6579`.
pub const B_BE_TMAC_EN: u32 = 0x2;
/// `reg.h:7693`.
pub const B_BE_TRIG_DIS_EHTTB: u32 = 0x1000000;
/// `reg.h:7730`.
pub const B_BE_TRXPTCL_ERROR_INDICA_MASK_CLR: u32 = 0x3ff;
/// `reg.h:7740`.
pub const B_BE_TRXPTCL_ERROR_INDICA_MASK_SET: u32 = 0x3ff;
/// `reg.h:6301`.
pub const B_BE_TXDMA_EN: u32 = 0x10;
/// `reg.h:6130`.
pub const B_BE_TXPKTCTL_B0_ERRFLAG_IMR_CLR: u32 = 0x3030f03;
/// `reg.h:6140`.
pub const B_BE_TXPKTCTL_B0_ERRFLAG_IMR_SET: u32 = 0x30f03;
/// `reg.h:6170`.
pub const B_BE_TXPKTCTL_B1_ERRFLAG_IMR_CLR: u32 = 0x3030f03;
/// `reg.h:6180`.
pub const B_BE_TXPKTCTL_B1_ERRFLAG_IMR_SET: u32 = 0x30f03;
/// `reg.h:4881`.
pub const B_BE_TXPKT_CTRL_EN: u32 = 0x2000000;
/// `reg.h:6633`.
pub const B_BE_TXSB_160M_MASK: u32 = 0xf000;
/// `reg.h:6644`.
pub const B_BE_TXSB_20M_MASK: u32 = 0xf;
/// `reg.h:6640`.
pub const B_BE_TXSB_40M_MASK: u32 = 0xf0;
/// `reg.h:6636`.
pub const B_BE_TXSB_80M_MASK: u32 = 0xf00;
/// `reg.h:6572`.
pub const B_BE_TXTIME_EN: u32 = 0x100;
/// `reg.h:7586`.
pub const B_BE_TX_ERROR_FLAG_IMR_1_CLR: u32 = 0x3fc3fc00;
/// `reg.h:7602`.
pub const B_BE_TX_ERROR_FLAG_IMR_1_SET: u32 = 0x3fc3fc00;
/// `reg.h:7512`.
pub const B_BE_TX_ERROR_FLAG_IMR_CLR: u32 = 0xffffc000;
/// `reg.h:7530`.
pub const B_BE_TX_ERROR_FLAG_IMR_SET: u32 = 0xffffc000;
/// `reg.h:5959`.
pub const B_BE_TX_HW_ACK_POLICY_EN: u32 = 0x2;
/// `reg.h:5960`.
pub const B_BE_TX_HW_SEQ_EN: u32 = 0x1;
/// `reg.h:5958`.
pub const B_BE_TX_MAC_MPDU_PROC_EN: u32 = 0x4;
/// `reg.h:7231`.
pub const B_BE_TX_PLT_GNT_WL: u32 = 0x1;
/// `reg.h:6322`.
pub const B_BE_TX_STOP1_MASK: u32 = 0x7fff;
/// `reg.h:6042`.
pub const B_BE_UC_MGNT_DEC: u32 = 0x10;
/// `reg.h:8149`.
pub const B_BE_UID_FILTER_MASK: u32 = 0xff000000;
/// `reg.h:8129`.
pub const B_BE_VHT_MU_SIGB_CRC_CHK: u32 = 0x20;
/// `reg.h:8130`.
pub const B_BE_VHT_SU_SIGB_CRC_CHK: u32 = 0x10;
/// `reg.h:6228`.
pub const B_BE_WARM_INIT: u32 = 0x20000000;
/// `reg.h:4167`.
pub const B_BE_WCPU_EN: u32 = 0x2;
/// `reg.h:4532`.
pub const B_BE_WCPU_FWDL_STATUS_MASK: u32 = 0x3c000000;
/// `reg.h:4361`.
pub const B_BE_WCPU_FW_DELAY_COUNT_MASK: u32 = 0x7fff;
/// `reg.h:4360`.
pub const B_BE_WCPU_FW_DELAY_COUNT_VALID: u32 = 0x8000;
/// `reg.h:4541`.
pub const B_BE_WCPU_ROM_CUT_GET: u32 = 0x100;
/// `reg.h:5582`.
pub const B_BE_WDE_ERR1_IMR_CLR: u32 = 0x100;
/// `reg.h:5583`.
pub const B_BE_WDE_ERR1_IMR_SET: u32 = 0x100;
/// `reg.h:5503`.
pub const B_BE_WDE_ERR_IMR_CLR: u32 = 0x3fff3fff;
/// `reg.h:5531`.
pub const B_BE_WDE_ERR_IMR_SET: u32 = 0x3fff3fff;
/// `reg.h:5465`.
pub const B_BE_WDE_FREE_PAGE_NUM_MASK: u32 = 0x1fff0000;
/// `reg.h:5467`.
pub const B_BE_WDE_PAGE_SEL_MASK: u32 = 0x3;
/// `reg.h:5561`.
pub const B_BE_WDE_Q0_MAX_SIZE_MASK: u32 = 0xfff0000;
/// `reg.h:5562`.
pub const B_BE_WDE_Q0_MIN_SIZE_MASK: u32 = 0xfff;
/// `reg.h:5466`.
pub const B_BE_WDE_START_BOUND_MASK: u32 = 0x7f00;
/// `reg.h:5776`.
pub const B_BE_WDRLS_ERR_IMR_CLR: u32 = 0x3337;
/// `reg.h:5785`.
pub const B_BE_WDRLS_ERR_IMR_SET: u32 = 0x3327;
/// `reg.h:5760`.
pub const B_BE_WDRLS_MODE_MASK: u32 = 0x3;
/// `reg.h:4533`.
pub const B_BE_WDT_PLT_RST_EN: u32 = 0x20000;
/// `reg.h:4351`.
pub const B_BE_WDT_WAKE_PCIE_EN: u32 = 0x400;
/// `reg.h:4352`.
pub const B_BE_WDT_WAKE_USB_EN: u32 = 0x200;
/// `reg.h:4879`.
pub const B_BE_WD_RLS_EN: u32 = 0x8000000;
/// `reg.h:4689`.
pub const B_BE_WHOLE_SYS_PWR_STE_MASK: u32 = 0x3ff0000;
/// `reg.h:4540`.
pub const B_BE_WLANCPU_FWDL_EN: u32 = 0x200;
/// `reg.h:4691`.
pub const B_BE_WLMAC_PWR_STE_MASK: u32 = 0x300;
/// `reg.h:6457`.
pub const B_BE_WL_ACT_SWCTRL: u32 = 0x400000;
/// `reg.h:6456`.
pub const B_BE_WL_ACT_VAL: u32 = 0x800000;
/// `reg.h:4676`.
pub const B_BE_WL_XTAL_SI_ADDR_MASK: u32 = 0xff;
/// `reg.h:4674`.
pub const B_BE_WL_XTAL_SI_BITMASK_MASK: u32 = 0xff0000;
/// `reg.h:4671`.
pub const B_BE_WL_XTAL_SI_CMD_POLL: u32 = 0x80000000;
/// `reg.h:4675`.
pub const B_BE_WL_XTAL_SI_DATA_MASK: u32 = 0xff00;
/// `reg.h:4673`.
pub const B_BE_WL_XTAL_SI_MODE_MASK: u32 = 0x3000000;
/// `reg.h:7665`.
pub const B_BE_WMAC_MBA_DUR_FORCE: u32 = 0x10000;
/// `reg.h:7697`.
pub const B_BE_WMAC_NAV_UPPER_EN: u32 = 0x4000000;
/// `reg.h:7701`.
pub const B_BE_WMAC_NAV_UPPER_MASK: u32 = 0xff00;
/// `reg.h:7699`.
pub const B_BE_WMAC_PLCP_UP_NAV_EN: u32 = 0x20000;
/// `reg.h:7676`.
pub const B_BE_WMAC_RESP_DCM_EN: u32 = 0x100000;
/// `reg.h:7675`.
pub const B_BE_WMAC_RESP_DOPPLEB_BE_EN: u32 = 0x200000;
/// `reg.h:7679`.
pub const B_BE_WMAC_RESP_REF_RATE_MASK: u32 = 0xfff;
/// `reg.h:7678`.
pub const B_BE_WMAC_RESP_REF_RATE_SEL: u32 = 0x1000;
/// `reg.h:6609`.
pub const B_BE_WMAC_RFMOD_MASK: u32 = 0x7;
/// `reg.h:7668`.
pub const B_BE_WMAC_SPEC_SIFS_CCK_MASK: u32 = 0xff;
/// `reg.h:7666`.
pub const B_BE_WMAC_SPEC_SIFS_OFDM_MASK: u32 = 0xff00;
/// `reg.h:7700`.
pub const B_BE_WMAC_TF_UP_NAV_EN: u32 = 0x10000;
/// `reg.h:3838`.
pub const B_BE_XTAL_OFF_A_DIE: u32 = 0x400000;
/// `reg.h:9411`.
pub const B_BKOFF_IBADC_A: u32 = 0xfc0000;
/// `reg.h:9474`.
pub const B_BKOFF_IBADC_B: u32 = 0xfc0000;
/// `reg.h:9948`.
pub const B_BK_FC0INV: u32 = 0x7ffff;
/// `reg.h:9778`.
pub const B_BMODE_PDTH_LIMIT_EN_MSK_V1: u32 = 0x40000000;
/// `reg.h:9774`.
pub const B_BMODE_PDTH_LOWER_BOUND_MSK_V1: u32 = 0xff000000;
/// `reg.h:3664`.
pub const B_BTC_RSP_ACK_HI: u32 = 0x400;
/// `reg.h:3662`.
pub const B_BTC_TX_BCN_HI: u32 = 0x400000;
/// `reg.h:3661`.
pub const B_BTC_TX_NULL_HI: u32 = 0x800000;
/// `reg.h:3663`.
pub const B_BTC_TX_TRI_HI: u32 = 0x20000;
/// `reg.h:9425`.
pub const B_BTG_PATH_A: u32 = 0x10;
/// `reg.h:9486`.
pub const B_BTG_PATH_B: u32 = 0x10;
/// `reg.h:9421`.
pub const B_BT_RXBY_WBADC_A: u32 = 0x80000000;
/// `reg.h:9482`.
pub const B_BT_RXBY_WBADC_B: u32 = 0x80000000;
/// `reg.h:9423`.
pub const B_BT_SHARE_A: u32 = 0x1;
/// `reg.h:9484`.
pub const B_BT_SHARE_B: u32 = 0x1;
/// `reg.h:9424`.
pub const B_BT_TRK_OFF_A: u32 = 0x2;
/// `reg.h:9485`.
pub const B_BT_TRK_OFF_B: u32 = 0x2;
/// `reg.h:9960`.
pub const B_BW40_2XFFT: u32 = 0x80000000;
/// `reg.h:9981`.
pub const B_BY_SLOPE: u32 = 0xff000000;
/// `reg.h:9950`.
pub const B_CCK_FC0INV: u32 = 0x7ffff;
/// `reg.h:9946`.
pub const B_CCK_RPL_OFST: u32 = 0xff;
/// `reg.h:8913`.
pub const B_CCX_EDCCA_OPT_MSK_V1: u32 = 0xf0;
/// `reg.h:8916`.
pub const B_CCX_EN_MSK: u32 = 0x1;
/// `reg.h:8915`.
pub const B_CCX_TRIG_OPT_MSK: u32 = 0x2;
/// `reg.h:10188`.
pub const B_CFIR_LUT_G3: u32 = 0x8;
/// `reg.h:10187`.
pub const B_CFIR_LUT_G5: u32 = 0x20;
/// `reg.h:9969`.
pub const B_CHBW_BW: u32 = 0x7000;
/// `reg.h:9970`.
pub const B_CHBW_PRICH: u32 = 0xf00;
/// `reg.h:8783`.
pub const B_CHINFO_DATA_BITMAP: u32 = 0x7fffff;
/// `reg.h:9752`.
pub const B_CHINFO_ELM_BITMAP: u32 = 0x7fffff;
/// `reg.h:9756`.
pub const B_CHINFO_SCAL: u32 = 0x100;
/// `reg.h:8778`.
pub const B_CHINFO_SEG: u32 = 0x1ff80;
/// `reg.h:8777`.
pub const B_CHINFO_SEG_LEN: u32 = 0x7;
/// `reg.h:9753`.
pub const B_CHINFO_SRC: u32 = 0xc0000000;
/// `reg.h:9755`.
pub const B_CHINFO_TYPE: u32 = 0x6;
/// `reg.h:8853`.
pub const B_CH_IDX_SEG0: u32 = 0xff0000;
/// `reg.h:8764`.
pub const B_CLK_640M: u32 = 0x4;
/// `reg.h:9023`.
pub const B_CLK_GCK: u32 = 0x1ffffff;
/// `reg.h:10161`.
pub const B_COEF_SEL_EN: u32 = 0x80000000;
/// `reg.h:10158`.
pub const B_COEF_SEL_IQC_V1: u32 = 0x3;
/// `reg.h:10160`.
pub const B_COEF_SEL_MDPD_V1: u32 = 0x300;
/// `reg.h:9020`.
pub const B_CTLTOP_ON: u32 = 0x800000;
/// `reg.h:9021`.
pub const B_CTLTOP_VAL: u32 = 0xf000;
/// `reg.h:9918`.
pub const B_DAC_CLK: u32 = 0xc0000000;
/// `reg.h:9958`.
pub const B_DBCC_EN: u32 = 0x1;
/// `reg.h:10003`.
pub const B_DBCC_FA: u32 = 0x1000;
/// `reg.h:9921`.
pub const B_DCFO_OPT_EN_BE: u32 = 0x20000;
/// `reg.h:9916`.
pub const B_DCFO_WEIGHT_MSK_BE: u32 = 0xf0000000;
/// `reg.h:8780`.
pub const B_DFS_CG_EN: u32 = 0x2;
/// `reg.h:8781`.
pub const B_DFS_FFT_EN: u32 = 0x1;
/// `reg.h:9639`.
pub const B_EDCCA_LVL_MSK0: u32 = 0xff;
/// `reg.h:9638`.
pub const B_EDCCA_LVL_MSK1: u32 = 0xff00;
/// `reg.h:9993`.
pub const B_EHTTB_EN: u32 = 0x8000;
/// `reg.h:9984`.
pub const B_EHT_MCS14: u32 = 0x80000000;
/// `reg.h:9987`.
pub const B_EHT_MCS15: u32 = 0x80000000;
/// `reg.h:9973`.
pub const B_EHT_RATE_TH: u32 = 0xf0000000;
/// `reg.h:8770`.
pub const B_EMLSR_PARM: u32 = 0xffff000;
/// `reg.h:8838`.
pub const B_ENABLE_CCK: u32 = 0x20;
/// `reg.h:8827`.
pub const B_EN_SND_WO_NDP: u32 = 0x2;
/// `reg.h:9961`.
pub const B_FC0: u32 = 0x1fff;
/// `reg.h:9966`.
pub const B_FC0_INV: u32 = 0x7f;
/// `reg.h:9427`.
pub const B_FORCE_FIR_A: u32 = 0x3;
/// `reg.h:9490`.
pub const B_FORCE_FIR_B: u32 = 0x3;
/// `reg.h:10429`.
pub const B_GAIN_MAP0_EN: u32 = 0x1;
/// `reg.h:10431`.
pub const B_GAIN_MAP1_EN: u32 = 0x1;
/// `reg.h:8973`.
pub const B_GNT_BT_WGT_EN: u32 = 0x200000;
/// `reg.h:10436`.
pub const B_GOTX_IQKDPK: u32 = 0x18000000;
/// `reg.h:9992`.
pub const B_HEERSU_EN: u32 = 0x80000;
/// `reg.h:9991`.
pub const B_HEMU_EN: u32 = 0x200000;
/// `reg.h:9985`.
pub const B_HE_RATE_TH: u32 = 0x78000000;
/// `reg.h:8819`.
pub const B_HTMCS_LMT: u32 = 0x300;
/// `reg.h:9988`.
pub const B_HT_VHT_TH: u32 = 0xfff;
/// `reg.h:9998`.
pub const B_HWGEN_EN: u32 = 0x2000000;
/// `reg.h:9345`.
pub const B_HWSI_ADD_CTL_MASK: u32 = 0x7;
/// `reg.h:9344`.
pub const B_HWSI_ADD_MASK: u32 = 0xff0;
/// `reg.h:9347`.
pub const B_HWSI_ADD_POLL_MASK: u32 = 0x3;
/// `reg.h:9346`.
pub const B_HWSI_ADD_RD: u32 = 0x4;
/// `reg.h:9352`.
pub const B_HWSI_DATA_ADDR: u32 = 0xff;
/// `reg.h:9351`.
pub const B_HWSI_DATA_VAL: u32 = 0xfffff00;
/// `reg.h:9356`.
pub const B_HWSI_VAL_BUSY: u32 = 0x20000000;
/// `reg.h:9355`.
pub const B_HWSI_VAL_RDONE: u32 = 0x80000000;
/// `reg.h:8944`.
pub const B_IFS_COLLECT_EN: u32 = 0x1000;
/// `reg.h:8948`.
pub const B_IFS_T1_EN_MSK: u32 = 0x8000;
/// `reg.h:8947`.
pub const B_IFS_T1_TH_HIGH_MSK: u32 = 0xffff0000;
/// `reg.h:8949`.
pub const B_IFS_T1_TH_LOW_MSK: u32 = 0x7fff;
/// `reg.h:8953`.
pub const B_IFS_T2_EN_MSK: u32 = 0x8000;
/// `reg.h:8952`.
pub const B_IFS_T2_TH_HIGH_MSK: u32 = 0xffff0000;
/// `reg.h:8954`.
pub const B_IFS_T2_TH_LOW_MSK: u32 = 0x7fff;
/// `reg.h:8958`.
pub const B_IFS_T3_EN_MSK: u32 = 0x8000;
/// `reg.h:8957`.
pub const B_IFS_T3_TH_HIGH_MSK: u32 = 0xffff0000;
/// `reg.h:8959`.
pub const B_IFS_T3_TH_LOW_MSK: u32 = 0x7fff;
/// `reg.h:8963`.
pub const B_IFS_T4_EN_MSK: u32 = 0x8000;
/// `reg.h:8962`.
pub const B_IFS_T4_TH_HIGH_MSK: u32 = 0xffff0000;
/// `reg.h:8964`.
pub const B_IFS_T4_TH_LOW_MSK: u32 = 0x7fff;
/// `reg.h:8969`.
pub const B_IOQ_IQK_DPK_CLKEN: u32 = 0x3;
/// `reg.h:9341`.
pub const B_IQKDPK_HC: u32 = 0x10000000;
/// `reg.h:10441`.
pub const B_IQK_DPK_PRST: u32 = 0x8000000;
/// `reg.h:8977`.
pub const B_IQK_DPK_RST: u32 = 0x1;
/// `reg.h:9468`.
pub const B_LNA6: u32 = 0xff000000;
/// `reg.h:9413`.
pub const B_LNA_IBADC_A: u32 = 0x3ffc0000;
/// `reg.h:9476`.
pub const B_LNA_IBADC_B: u32 = 0x3ffc0000;
/// `reg.h:160`.
pub const B_MAC_AX_BTGS1_NOTIFY: u32 = 0x1;
/// `reg.h:159`.
pub const B_MAC_AX_SB_DRV_MASK: u32 = 0xffffff;
/// `reg.h:158`.
pub const B_MAC_AX_SB_FW_MASK: u32 = 0x7f000000;
/// `reg.h:8894`.
pub const B_MAC_SEL: u32 = 0xe0000;
/// `reg.h:9982`.
pub const B_MAG_AB: u32 = 0xffffff;
/// `reg.h:8914`.
pub const B_MEASUREMENT_TRIG_MSK: u32 = 0x4;
/// `reg.h:9943`.
pub const B_MGAIN_BIAS_BW20: u32 = 0xf;
/// `reg.h:9944`.
pub const B_MGAIN_BIAS_BW40: u32 = 0xf0;
/// `reg.h:9979`.
pub const B_MGA_AEND: u32 = 0xff000000;
/// `reg.h:8830`.
pub const B_NSS_MAX: u32 = 0x1c000;
/// `reg.h:8831`.
pub const B_N_USR_MAX: u32 = 0x3fc0;
/// `reg.h:9405`.
pub const B_OP1DB_A: u32 = 0xff000000;
/// `pci.h:32`.
pub const B_PCIE_BIT_PINOUT_DIS: u32 = 0x8;
/// `pci.h:39`.
pub const B_PCIE_BIT_RD_SEL: u32 = 0x4;
/// `reg.h:9927`.
pub const B_PCOEFF01: u32 = 0xffffff;
/// `reg.h:9929`.
pub const B_PCOEFF23: u32 = 0xffffff;
/// `reg.h:9931`.
pub const B_PCOEFF45: u32 = 0xffffff;
/// `reg.h:9933`.
pub const B_PCOEFF67: u32 = 0xffffff;
/// `reg.h:9935`.
pub const B_PCOEFF89: u32 = 0xffffff;
/// `reg.h:9937`.
pub const B_PCOEFFAB: u32 = 0xffffff;
/// `reg.h:9939`.
pub const B_PCOEFFCD: u32 = 0xffffff;
/// `reg.h:9941`.
pub const B_PCOEFFEF: u32 = 0xffffff;
/// `reg.h:8987`.
pub const B_PD_ARBITER_OFF: u32 = 0x80000000;
/// `reg.h:8966`.
pub const B_PD_HIT_DIS: u32 = 0x200;
/// `reg.h:8886`.
pub const B_PMAC_GNT_P1: u32 = 0x1e0000;
/// `reg.h:9999`.
pub const B_PWROFST_COMP: u32 = 0x100000;
/// `reg.h:8841`.
pub const B_RSTB_ASYNC_ALL: u32 = 0x2;
/// `reg.h:9417`.
pub const B_RXBY_WBADC_A: u32 = 0x7c00;
/// `reg.h:9480`.
pub const B_RXBY_WBADC_B: u32 = 0x7c00;
/// `reg.h:8833`.
pub const B_RXCCA_BE1_DIS: u32 = 0x1;
/// `reg.h:8824`.
pub const B_RXEHTTB_NSS_MAX: u32 = 0x1c000;
/// `reg.h:8821`.
pub const B_RXEHT_NSS_MAX: u32 = 0x1c;
/// `reg.h:8823`.
pub const B_RXEHT_N_USER_MAX: u32 = 0xff000000;
/// `reg.h:9965`.
pub const B_RX_1RCCA: u32 = 0x3c000;
/// `reg.h:9964`.
pub const B_RX_BT_SG0: u32 = 0x3c00000;
/// `reg.h:9749`.
pub const B_S0S1_CSI_WGT_EN: u32 = 0x1;
/// `reg.h:9977`.
pub const B_SC_CORNER: u32 = 0x7ff;
/// `reg.h:9642`.
pub const B_SEG0R_PD_LOWER_BOUND_MSK: u32 = 0x7c0;
/// `reg.h:9640`.
pub const B_SEG0R_PD_SPATIAL_REUSE_EN_MSK_V1: u32 = 0x40000000;
/// `reg.h:9956`.
pub const B_SEGSND_EN: u32 = 0x80000000;
/// `reg.h:9975`.
pub const B_SLOPE_A: u32 = 0x3fff;
/// `reg.h:9974`.
pub const B_SLOPE_B: u32 = 0xfffc000;
/// `reg.h:9963`.
pub const B_SMALLBW: u32 = 0xc0000000;
/// `reg.h:8775`.
pub const B_SPOOF_CG_EN: u32 = 0x20000;
/// `reg.h:8858`.
pub const B_STS_DIS_TRIG_BY_BRK: u32 = 0x4;
/// `reg.h:8857`.
pub const B_STS_DIS_TRIG_BY_FAIL: u32 = 0x8;
/// `reg.h:9996`.
pub const B_SU_PUNC_EN: u32 = 0x2;
/// `reg.h:9990`.
pub const B_TB_EN: u32 = 0x800000;
/// `reg.h:8829`.
pub const B_TB_NSS_MAX: u32 = 0x3800000;
/// `reg.h:9472`.
pub const B_TIA0_B: u32 = 0xff;
/// `reg.h:9407`.
pub const B_TIA10_A: u32 = 0xffff;
/// `reg.h:9470`.
pub const B_TIA10_B: u32 = 0xffff;
/// `reg.h:10446`.
pub const B_TSSI_CONT_EN: u32 = 0x8;
/// `reg.h:10460`.
pub const B_TSSI_K_OFDM_P0: u32 = 0x3ff00000;
/// `reg.h:10271`.
pub const B_TSSI_K_OFDM_RF1_P0: u32 = 0x3ff;
/// `reg.h:10458`.
pub const B_TXAGC_CCK_REF_DBM_P0: u32 = 0x3fe00;
/// `reg.h:10269`.
pub const B_TXAGC_CCK_REF_DBM_RF1_P0: u32 = 0xff800;
/// `reg.h:10457`.
pub const B_TXAGC_OFDM_REF_DBM_P0: u32 = 0x1ff;
/// `reg.h:10268`.
pub const B_TXAGC_OFDM_REF_DBM_RF1_P0: u32 = 0x7fc;
/// `reg.h:9925`.
pub const B_TXFCTR_EN: u32 = 0x80000;
/// `reg.h:9923`.
pub const B_TXFCTR_THD: u32 = 0xffc00;
/// `reg.h:8982`.
pub const B_TXGATING_EN: u32 = 0x10;
/// `reg.h:10451`.
pub const B_TXPWRB_MAX_BE: u32 = 0x1ff000;
/// `reg.h:10443`.
pub const B_TXPWR_RSTA: u32 = 0x10000;
/// `reg.h:10462`.
pub const B_TXPWR_RSTB: u32 = 0x10000;
/// `reg.h:8985`.
pub const B_TXRFC_RST: u32 = 0xe00000;
/// `reg.h:8996`.
pub const B_TX_COLLISION_T2R_ST_BE_M: u32 = 0x3f00;
/// `reg.h:8993`.
pub const B_UDP_COEEF: u32 = 0x80000;
/// `reg.h:8818`.
pub const B_VHTMCS_LMT: u32 = 0x600000;
/// `reg.h:8542`.
pub const CFGCH_BAND0_5G: u32 = 0x1;
/// `reg.h:8534`.
pub const CFGCH_BAND1_5G: u32 = 0x1;
/// `reg.h:2211`.
pub const CMAC0_ERR_IMR_EN: u32 = 0xffffffff;
/// `reg.h:2212`.
pub const CMAC1_ERR_IMR_EN: u32 = 0xffffffff;
/// `reg.h:676`.
pub const DMAC_ERR_IMR_EN: u32 = 0xffffffff;
/// `pci.h:1107`.
pub const DMA_BUSY1_CHECK_BE: u32 = 0x7fff;
/// `rtw8922a.c:23`.
pub const HE_N_USER_MAX_8922A: u32 = 0x4;
/// `mac.h:184`.
pub const MAC_AX_HDR_CNV_SIZE_0: u32 = 0x0;
/// `reg.h:332`.
pub const MAC_AX_MAC_LPS: u32 = 0x2;
/// `reg.h:330`.
pub const MAC_AX_MAC_OFF: u32 = 0x0;
/// `reg.h:331`.
pub const MAC_AX_MAC_ON: u32 = 0x1;
/// `reg.h:162`.
pub const MAC_AX_NOTIFY_PWR_MAJOR: u32 = 0x80;
/// `reg.h:161`.
pub const MAC_AX_NOTIFY_TP_MAJOR: u32 = 0x81;
/// `mac.h:178`.
pub const MAC_AX_PHY_RPT_SIZE_8: u32 = 0x1;
/// `reg.h:4690`.
pub const MAC_AX_SYS_ACT: u32 = 0x220;
/// `pci.h:22`.
pub const MANUAL_LVL_MASK: u32 = 0x1e0;
/// `core.h:42`.
pub const MASKHWORD: u32 = 0xffff0000;
/// `reg.h:6101`.
pub const MPDU_INFO_B1_OFST: u32 = 0x12;
/// `reg.h:3097`.
pub const NAV_25MS: u32 = 0xc4;
/// `pci.h:48`.
pub const OFFSET_CAL_MASK: u32 = 0xf0;
/// `pci.h:26`.
pub const OFFSET_CAL_MODE: u32 = 0x2000;
/// `pci.h:47`.
pub const OOBS_LEVEL_MASK: u32 = 0x1f00;
/// `pci.h:16`.
pub const OOBS_SEN_MASK: u32 = 0x3e;
/// `pci.h:1024`.
pub const PCIE_SER_TIMER_UNIT: u32 = 0x2;
/// `reg.h:592`.
pub const PCI_LTR_IDLE_TIMER_3_2MS: u32 = 0x7;
/// `reg.h:599`.
pub const PCI_LTR_SPC_500US: u32 = 0x2;
/// `reg.h:1597`.
pub const PLE_MGN_INI_RDY: u32 = 0x3;
/// `mac.h:146`.
pub const PLE_QTAID_B0_TXPL: u32 = 0x0;
/// `mac.h:152`.
pub const PLE_QTAID_CMAC0_RX: u32 = 0x6;
/// `reg.h:1984`.
pub const PRELD_AMSDU_SIZE: u32 = 0x34;
/// `reg.h:6111`.
pub const PRELD_B0_ACQ_ENT_NUM_8922A: u32 = 0x8;
/// `reg.h:1982`.
pub const PRELD_B0_ENT_NUM: u32 = 0xa;
/// `reg.h:6112`.
pub const PRELD_B1_ACQ_ENT_NUM_8922A: u32 = 0x2;
/// `reg.h:2054`.
pub const PRELD_B1_ENT_NUM: u32 = 0x4;
/// `reg.h:6108`.
pub const PRELD_MISCQ_ENT_NUM_8922A: u32 = 0x2;
/// `reg.h:1985`.
pub const PRELD_NEXT_MIN_SIZE: u32 = 0xff;
/// `reg.h:1991`.
pub const PRELD_NEXT_WND: u32 = 0x1;
/// `pci.h:15`.
pub const RAC_ANA03: u32 = 0x3;
/// `pci.h:17`.
pub const RAC_ANA09: u32 = 0x9;
/// `pci.h:21`.
pub const RAC_ANA0B: u32 = 0xb;
/// `pci.h:25`.
pub const RAC_ANA0D: u32 = 0xd;
/// `pci.h:28`.
pub const RAC_ANA10: u32 = 0x10;
/// `pci.h:38`.
pub const RAC_ANA19: u32 = 0x19;
/// `pci.h:46`.
pub const RAC_ANA1F: u32 = 0x1f;
/// `pci.h:147`.
pub const RAC_MULT: u32 = 0x2;
/// `core.h:45`.
pub const RFREG_MASK: u32 = 0xfffff;
/// `reg.h:8620`.
pub const RR_BIASA: u32 = 0x60;
/// `reg.h:8624`.
pub const RR_BIASA_TXA_V1: u32 = 0xf00;
/// `reg.h:8626`.
pub const RR_BIASA_TXG_V1: u32 = 0xf;
/// `reg.h:8623`.
pub const RR_BIASD_TXA_V1: u32 = 0xf000;
/// `reg.h:8625`.
pub const RR_BIASD_TXG_V1: u32 = 0xf0;
/// `reg.h:8530`.
pub const RR_CFGCH: u32 = 0x18;
/// `reg.h:8540`.
pub const RR_CFGCH_BAND0: u32 = 0x300;
/// `reg.h:8532`.
pub const RR_CFGCH_BAND1: u32 = 0x30000;
/// `reg.h:8544`.
pub const RR_CFGCH_BW_V2: u32 = 0x1c00;
/// `reg.h:8551`.
pub const RR_CFGCH_CH: u32 = 0xff;
/// `reg.h:8531`.
pub const RR_CFGCH_V1: u32 = 0x10018;
/// `reg.h:8576`.
pub const RR_LUTWA: u32 = 0x33;
/// `reg.h:8581`.
pub const RR_LUTWD0: u32 = 0x3f;
/// `reg.h:8580`.
pub const RR_LUTWD1: u32 = 0x3e;
/// `reg.h:8756`.
pub const RR_LUTWE: u32 = 0xef;
/// `reg.h:8505`.
pub const RR_MODOPT: u32 = 0x1;
/// `reg.h:8488`.
pub const RR_MOD_MASK: u32 = 0xf0000;
/// `reg.h:8708`.
pub const RR_POW: u32 = 0xa0;
/// `reg.h:8709`.
pub const RR_POW_SYN: u32 = 0xc;
/// `reg.h:8710`.
pub const RR_POW_SYN_V1: u32 = 0xf;
/// `reg.h:8508`.
pub const RR_TXG_SEL: u32 = 0xe0000;
/// `phy.h:10`.
pub const RTW89_BBMCU_ADDR_OFFSET: u32 = 0x30000;
/// `fw.h:4348`.
pub const RTW89_FW_ELEMENT_ID_TXPWR_TRK: u32 = 0x12;
/// `mac.h:591`.
pub const RTW89_MAC_BE_BAND_REG_OFFSET: u32 = 0x4000;
/// `phy.h:11`.
pub const RTW89_RF_ADDR_ADSEL_MASK: u32 = 0x10000;
/// `phy.h:532`.
pub const RTW89_TXPWR_LMT_PAGE_SIZE_BE: u32 = 0x4c;
/// `phy.h:561`.
pub const RTW89_TXPWR_LMT_RU_PAGE_SIZE_BE: u32 = 0x50;
/// `reg.h:8170`.
pub const RX_FLTR_FRAME_ACCEPT_BE: u32 = 0xffff;
/// `reg.h:9025`.
pub const R_ADC_FIFO_V1: u32 = 0x10fc;
/// `reg.h:9336`.
pub const R_AFEDAC0: u32 = 0x2a5c;
/// `reg.h:9338`.
pub const R_AFEDAC1: u32 = 0x2a60;
/// `reg.h:9967`.
pub const R_ANT_CHBW: u32 = 0x6b54;
/// `reg.h:1594`.
pub const R_AX_PLE_INI_STATUS: u32 = 0x9100;
/// `reg.h:1386`.
pub const R_AX_WDE_INI_STATUS: u32 = 0x8d00;
/// `reg.h:9412`.
pub const R_BACKOFF_A: u32 = 0x40e4;
/// `reg.h:9475`.
pub const R_BACKOFF_B: u32 = 0x44e4;
/// `reg.h:8763`.
pub const R_BBCLK: u32 = 0x0;
/// `reg.h:9983`.
pub const R_BEDGE: u32 = 0x6bfc;
/// `reg.h:9986`.
pub const R_BEDGE2: u32 = 0x6c00;
/// `reg.h:9989`.
pub const R_BEDGE3: u32 = 0x6c04;
/// `reg.h:9997`.
pub const R_BEDGE5: u32 = 0x6c10;
/// `reg.h:8180`.
pub const R_BE_ADDR_CAM_CTRL: u32 = 0x11434;
/// `reg.h:3958`.
pub const R_BE_AFE_CTRL1: u32 = 0x24;
/// `reg.h:4628`.
pub const R_BE_AFE_ON_CTRL1: u32 = 0x244;
/// `reg.h:7128`.
pub const R_BE_AGG_LEN_HT_0: u32 = 0x10814;
/// `reg.h:7118`.
pub const R_BE_AMPDU_AGG_LIMIT: u32 = 0x10810;
/// `reg.h:3905`.
pub const R_BE_ANAPAR_POW_MAC: u32 = 0x16;
/// `reg.h:4758`.
pub const R_BE_AON_WDT_TMR: u32 = 0x306c;
/// `reg.h:4765`.
pub const R_BE_AXIDMA_WDT_TMR: u32 = 0x3060;
/// `reg.h:5824`.
pub const R_BE_BBRPT_CHINFO_ERR_IMR: u32 = 0x9628;
/// `reg.h:5817`.
pub const R_BE_BBRPT_COM_ERR_IMR: u32 = 0x9608;
/// `reg.h:5832`.
pub const R_BE_BBRPT_DFS_ERR_IMR: u32 = 0x9638;
/// `reg.h:6982`.
pub const R_BE_BCNERLYINT_CFG_P0: u32 = 0x1040c;
/// `reg.h:6977`.
pub const R_BE_BCN_AREA_P0: u32 = 0x10408;
/// `reg.h:7028`.
pub const R_BE_BCN_CNT_TMR_P0: u32 = 0x10434;
/// `reg.h:8250`.
pub const R_BE_BCN_PSR_RPT_P0: u32 = 0x11484;
/// `reg.h:6994`.
pub const R_BE_BCN_SPACE_CFG_P0: u32 = 0x10414;
/// `reg.h:7800`.
pub const R_BE_BFMEE_RESP_OPTION: u32 = 0x11180;
/// `reg.h:4867`.
pub const R_BE_BOOT_DBG: u32 = 0x78f0;
/// `reg.h:4547`.
pub const R_BE_BOOT_REASON: u32 = 0x1e6;
/// `reg.h:8228`.
pub const R_BE_BSSID_SRC_CTRL: u32 = 0x1144b;
/// `reg.h:6451`.
pub const R_BE_BT_BREAK_TABLE: u32 = 0xe344;
/// `reg.h:7219`.
pub const R_BE_BT_PLT: u32 = 0x1087c;
/// `reg.h:8466`.
pub const R_BE_C0_TXPWR_IMR: u32 = 0x128e0;
/// `reg.h:6811`.
pub const R_BE_CCA_CFG_0: u32 = 0x10340;
/// `reg.h:6389`.
pub const R_BE_CH0_PAGE_CTRL: u32 = 0xb718;
/// `reg.h:5845`.
pub const R_BE_CH_INFO_DBGFLAG_IMR: u32 = 0x9688;
/// `reg.h:6384`.
pub const R_BE_CH_PAGE_CTRL: u32 = 0xb704;
/// `reg.h:6587`.
pub const R_BE_CK_EN: u32 = 0x10004;
/// `reg.h:7691`.
pub const R_BE_CLIENT_OM_CTRL: u32 = 0x11040;
/// `reg.h:6678`.
pub const R_BE_CMAC_ERR_IMR: u32 = 0x10160;
/// `reg.h:6679`.
pub const R_BE_CMAC_ERR_IMR_C1: u32 = 0x14160;
/// `reg.h:6555`.
pub const R_BE_CMAC_FUNC_EN: u32 = 0x10000;
/// `reg.h:6443`.
pub const R_BE_CMAC_SHARE_ACQCHK_CFG_0: u32 = 0xe010;
/// `reg.h:6433`.
pub const R_BE_CMAC_SHARE_FUNC_EN: u32 = 0xe000;
/// `reg.h:5933`.
pub const R_BE_CPUIO_ERR_IMR: u32 = 0x9888;
/// `reg.h:6835`.
pub const R_BE_CTN_CFG_0: u32 = 0x1034c;
/// `reg.h:6861`.
pub const R_BE_CTN_DRV_TXEN: u32 = 0x10398;
/// `reg.h:8166`.
pub const R_BE_CTRL_FLTR: u32 = 0x11424;
/// `reg.h:5994`.
pub const R_BE_CUT_AMSDU_CTRL: u32 = 0x9c94;
/// `reg.h:8176`.
pub const R_BE_DATA_FLTR: u32 = 0x1142c;
/// `reg.h:4701`.
pub const R_BE_DCPU_PLATFORM_ENABLE: u32 = 0x888;
/// `reg.h:5364`.
pub const R_BE_DISP_CPU_IMR: u32 = 0x8878;
/// `reg.h:5446`.
pub const R_BE_DISP_FWD_WLAN_0: u32 = 0x8938;
/// `reg.h:5285`.
pub const R_BE_DISP_HOST_IMR: u32 = 0x8874;
/// `reg.h:5215`.
pub const R_BE_DISP_OTHER_IMR: u32 = 0x8870;
/// `reg.h:8112`.
pub const R_BE_DLK_PROTECT_CTL: u32 = 0x11402;
/// `reg.h:4899`.
pub const R_BE_DMAC_CLK_EN: u32 = 0x8404;
/// `reg.h:5079`.
pub const R_BE_DMAC_ERR_IMR: u32 = 0x8520;
/// `reg.h:4874`.
pub const R_BE_DMAC_FUNC_EN: u32 = 0x8400;
/// `reg.h:4958`.
pub const R_BE_DMAC_SYS_CR32B: u32 = 0x842c;
/// `reg.h:4945`.
pub const R_BE_DMAC_TABLE_CTRL: u32 = 0x8420;
/// `reg.h:8246`.
pub const R_BE_DRV_INFO_OPTION: u32 = 0x11470;
/// `reg.h:7018`.
pub const R_BE_DTIM_CTRL_P0: u32 = 0x10426;
/// `reg.h:6789`.
pub const R_BE_EDCA_BCNQ_PARAM: u32 = 0x10324;
/// `reg.h:3996`.
pub const R_BE_EFUSE_CTRL: u32 = 0x30;
/// `reg.h:4002`.
pub const R_BE_EFUSE_CTRL_1_V1: u32 = 0x34;
/// `reg.h:4231`.
pub const R_BE_EFUSE_CTRL_2_V1: u32 = 0xa4;
/// `reg.h:4135`.
pub const R_BE_FEN_RST_ENABLE: u32 = 0x84;
/// `reg.h:4363`.
pub const R_BE_FWS0IMR: u32 = 0x190;
/// `reg.h:4396`.
pub const R_BE_FWS0ISR: u32 = 0x194;
/// `reg.h:4359`.
pub const R_BE_FW_AUTO_CAL_DELAY: u32 = 0x188;
/// `reg.h:6616`.
pub const R_BE_GID_POSITION0: u32 = 0x10070;
/// `reg.h:6618`.
pub const R_BE_GID_POSITION1: u32 = 0x10074;
/// `reg.h:6620`.
pub const R_BE_GID_POSITION2: u32 = 0x10078;
/// `reg.h:6622`.
pub const R_BE_GID_POSITION3: u32 = 0x1007c;
/// `reg.h:6624`.
pub const R_BE_GID_POSITION_EN0: u32 = 0x10080;
/// `reg.h:6626`.
pub const R_BE_GID_POSITION_EN1: u32 = 0x10084;
/// `reg.h:6453`.
pub const R_BE_GNT_SW_CTRL: u32 = 0xe348;
/// `reg.h:4005`.
pub const R_BE_GPIO_MUXCFG: u32 = 0x40;
/// `reg.h:4344`.
pub const R_BE_HALT_C2H: u32 = 0x16c;
/// `reg.h:4338`.
pub const R_BE_HALT_C2H_CTRL: u32 = 0x164;
/// `reg.h:4341`.
pub const R_BE_HALT_H2C: u32 = 0x168;
/// `reg.h:4335`.
pub const R_BE_HALT_H2C_CTRL: u32 = 0x160;
/// `pci.h:1081`.
pub const R_BE_HAXI_DMA_BUSY1: u32 = 0xb01c;
/// `reg.h:6305`.
pub const R_BE_HAXI_DMA_STOP1: u32 = 0xb010;
/// `pci.h:1116`.
pub const R_BE_HAXI_EXP_CTRL_V1: u32 = 0xb020;
/// `reg.h:6338`.
pub const R_BE_HAXI_IDCT_MSK: u32 = 0xb0b8;
/// `reg.h:6283`.
pub const R_BE_HAXI_INIT_CFG1: u32 = 0xb000;
/// `reg.h:6335`.
pub const R_BE_HAXI_MST_WDT_TIMEOUT_SEL_V1: u32 = 0xb02c;
/// `reg.h:6372`.
pub const R_BE_HCI_FC_CTRL: u32 = 0xb700;
/// `reg.h:4861`.
pub const R_BE_HCI_FUNC_EN: u32 = 0x7880;
/// `reg.h:4082`.
pub const R_BE_HCI_OPT_CTRL: u32 = 0x74;
/// `reg.h:5955`.
pub const R_BE_HDR_SHCUT_SETTING: u32 = 0x9b00;
/// `reg.h:6921`.
pub const R_BE_HE_CTN_CHK_CCA_NAV: u32 = 0x103c4;
/// `reg.h:6902`.
pub const R_BE_HE_SIFS_CHK_CCA_NAV: u32 = 0x103b4;
/// `reg.h:4503`.
pub const R_BE_HISR0: u32 = 0x1a4;
/// `reg.h:5986`.
pub const R_BE_HW_PPDU_STATUS: u32 = 0x9c30;
/// `reg.h:4688`.
pub const R_BE_IC_PWR_STATE: u32 = 0x3f0;
/// `reg.h:6249`.
pub const R_BE_INTERRUPT_MASK_REG: u32 = 0xa3f0;
/// `pci.h:968`.
pub const R_BE_L1_2_CTRL_HCILDO: u32 = 0x3110;
/// `reg.h:5837`.
pub const R_BE_LA_ERRFLAG_IMR: u32 = 0x9668;
/// `reg.h:4760`.
pub const R_BE_LA_MODE_WDT_TMR: u32 = 0x309c;
/// `reg.h:4768`.
pub const R_BE_LOCAL_WDT_TMR: u32 = 0x3084;
/// `reg.h:6430`.
pub const R_BE_LTPC_T0_PATH0: u32 = 0xba28;
/// `reg.h:6431`.
pub const R_BE_LTPC_T0_PATH1: u32 = 0xbb28;
/// `reg.h:4928`.
pub const R_BE_LTR_CFG_0: u32 = 0x8414;
/// `reg.h:4938`.
pub const R_BE_LTR_CFG_1: u32 = 0x8418;
/// `reg.h:4921`.
pub const R_BE_LTR_CTRL_0: u32 = 0x8410;
/// `reg.h:4818`.
pub const R_BE_LTR_DECISION_CTRL_V1: u32 = 0x3610;
/// `reg.h:4835`.
pub const R_BE_LTR_LATENCY_IDX0_V1: u32 = 0x3614;
/// `reg.h:4836`.
pub const R_BE_LTR_LATENCY_IDX1_V1: u32 = 0x3618;
/// `reg.h:4838`.
pub const R_BE_LTR_LATENCY_IDX3_V1: u32 = 0x3620;
/// `reg.h:7681`.
pub const R_BE_MAC_LOOPBACK: u32 = 0x11020;
/// `reg.h:7042`.
pub const R_BE_MBSSID_CTRL: u32 = 0x10568;
/// `reg.h:7174`.
pub const R_BE_MBSSID_DROP_0: u32 = 0x1083c;
/// `reg.h:4759`.
pub const R_BE_MDIO_WDT_TMR: u32 = 0x3090;
/// `reg.h:4278`.
pub const R_BE_MEM_PWR_CTRL: u32 = 0xd0;
/// `reg.h:8172`.
pub const R_BE_MGNT_FLTR: u32 = 0x11428;
/// `reg.h:6195`.
pub const R_BE_MLO_ERR_IDCT_IMR: u32 = 0xa128;
/// `reg.h:6189`.
pub const R_BE_MLO_INIT_CTL: u32 = 0xa114;
/// `reg.h:5967`.
pub const R_BE_MPDU_PROC: u32 = 0x9c00;
/// `reg.h:6017`.
pub const R_BE_MPDU_RX_ERR_IMR: u32 = 0x9cf4;
/// `reg.h:5962`.
pub const R_BE_MPDU_TX_ERR_IMR: u32 = 0x9bf4;
/// `reg.h:6850`.
pub const R_BE_MUEDCA_EN: u32 = 0x10370;
/// `reg.h:7062`.
pub const R_BE_P0MB_HGQ_WINDOW_CFG_0: u32 = 0x10590;
/// `pci.h:284`.
pub const R_BE_PCIE_FRZ_CLK: u32 = 0x3004;
/// `pci.h:340`.
pub const R_BE_PCIE_LAT_CTRL: u32 = 0x3044;
/// `pci.h:989`.
pub const R_BE_PCIE_MIT0_CNT: u32 = 0x3334;
/// `pci.h:981`.
pub const R_BE_PCIE_MIT0_TMR: u32 = 0x3330;
/// `pci.h:995`.
pub const R_BE_PCIE_MIT_CH_EN: u32 = 0x3338;
/// `pci.h:324`.
pub const R_BE_PCIE_MIX_CFG: u32 = 0x300c;
/// `pci.h:309`.
pub const R_BE_PCIE_PS_CTRL: u32 = 0x3008;
/// `reg.h:7770`.
pub const R_BE_PHYINFO_ERR_IMR_V1: u32 = 0x110f8;
/// `reg.h:5947`.
pub const R_BE_PKTIN_ERR_IMR: u32 = 0x9a20;
/// `pci.h:977`.
pub const R_BE_PL1_DBG_INFO: u32 = 0x3120;
/// `reg.h:4157`.
pub const R_BE_PLATFORM_ENABLE: u32 = 0x88;
/// `reg.h:8123`.
pub const R_BE_PLCP_HDR_FLTR: u32 = 0x11404;
/// `reg.h:5590`.
pub const R_BE_PLE_BUFMGN_CTL: u32 = 0x9010;
/// `reg.h:5737`.
pub const R_BE_PLE_ERRFLAG1_IMR: u32 = 0x90c0;
/// `reg.h:5595`.
pub const R_BE_PLE_ERR_IMR: u32 = 0x9038;
/// `reg.h:5585`.
pub const R_BE_PLE_PKTBUF_CFG: u32 = 0x9008;
/// `reg.h:5681`.
pub const R_BE_PLE_QTA0_CFG: u32 = 0x9040;
/// `reg.h:5721`.
pub const R_BE_PLE_QTA10_CFG: u32 = 0x9068;
/// `reg.h:5725`.
pub const R_BE_PLE_QTA11_CFG: u32 = 0x906c;
/// `reg.h:5729`.
pub const R_BE_PLE_QTA12_CFG: u32 = 0x9070;
/// `reg.h:5685`.
pub const R_BE_PLE_QTA1_CFG: u32 = 0x9044;
/// `reg.h:5689`.
pub const R_BE_PLE_QTA2_CFG: u32 = 0x9048;
/// `reg.h:5693`.
pub const R_BE_PLE_QTA3_CFG: u32 = 0x904c;
/// `reg.h:5697`.
pub const R_BE_PLE_QTA4_CFG: u32 = 0x9050;
/// `reg.h:5701`.
pub const R_BE_PLE_QTA5_CFG: u32 = 0x9054;
/// `reg.h:5705`.
pub const R_BE_PLE_QTA6_CFG: u32 = 0x9058;
/// `reg.h:5709`.
pub const R_BE_PLE_QTA7_CFG: u32 = 0x905c;
/// `reg.h:5713`.
pub const R_BE_PLE_QTA8_CFG: u32 = 0x9060;
/// `reg.h:5717`.
pub const R_BE_PLE_QTA9_CFG: u32 = 0x9064;
/// `reg.h:6213`.
pub const R_BE_PLRLS_ERR_IMR: u32 = 0xa218;
/// `reg.h:4265`.
pub const R_BE_PMC_DBG_CTRL2: u32 = 0xcc;
/// `reg.h:6951`.
pub const R_BE_PORT_CFG_P0: u32 = 0x10400;
/// `reg.h:8208`.
pub const R_BE_PPDU_STAT: u32 = 0x11440;
/// `reg.h:6797`.
pub const R_BE_PREBKF_CFG_0: u32 = 0x10338;
/// `reg.h:6804`.
pub const R_BE_PREBKF_CFG_1: u32 = 0x1033c;
/// `reg.h:7233`.
pub const R_BE_PTCL_BSS_COLOR_0: u32 = 0x108a0;
/// `reg.h:7067`.
pub const R_BE_PTCL_COMMON_SETTING_0: u32 = 0x10800;
/// `reg.h:7324`.
pub const R_BE_PTCL_FSM_MON: u32 = 0x108e8;
/// `reg.h:7251`.
pub const R_BE_PTCL_IMR0: u32 = 0x108c0;
/// `reg.h:7269`.
pub const R_BE_PTCL_IMR1: u32 = 0x108c8;
/// `reg.h:7244`.
pub const R_BE_PTCL_IMR_2: u32 = 0x108b8;
/// `reg.h:6649`.
pub const R_BE_PTCL_RRSR0: u32 = 0x1008c;
/// `reg.h:6656`.
pub const R_BE_PTCL_RRSR1: u32 = 0x10090;
/// `reg.h:7335`.
pub const R_BE_PTCL_TX_CTN_SEL: u32 = 0x108ec;
/// `reg.h:6402`.
pub const R_BE_PUB_PAGE_CTRL1: u32 = 0xb790;
/// `reg.h:6406`.
pub const R_BE_PUB_PAGE_CTRL2: u32 = 0xb794;
/// `reg.h:6409`.
pub const R_BE_PUB_PAGE_INFO1: u32 = 0xb79c;
/// `reg.h:6413`.
pub const R_BE_PUB_PAGE_INFO2: u32 = 0xb7a0;
/// `reg.h:8416`.
pub const R_BE_PWR_BOOST: u32 = 0x11a40;
/// `reg.h:8458`.
pub const R_BE_PWR_BY_RATE: u32 = 0x11e00;
/// `reg.h:8462`.
pub const R_BE_PWR_BY_RATE_END: u32 = 0x12044;
/// `reg.h:8439`.
pub const R_BE_PWR_COEX_CTRL: u32 = 0x11a54;
/// `reg.h:8403`.
pub const R_BE_PWR_FORCE_LMT: u32 = 0x11a28;
/// `reg.h:8423`.
pub const R_BE_PWR_FORCE_MACID: u32 = 0x11a48;
/// `reg.h:8454`.
pub const R_BE_PWR_FTM: u32 = 0x11b00;
/// `reg.h:8455`.
pub const R_BE_PWR_FTM_SS: u32 = 0x11b04;
/// `reg.h:8389`.
pub const R_BE_PWR_LISTEN_PATH: u32 = 0x11988;
/// `reg.h:8460`.
pub const R_BE_PWR_LMT: u32 = 0x11fac;
/// `reg.h:6552`.
pub const R_BE_PWR_MACID_LMT_BASE: u32 = 0xed00;
/// `reg.h:6550`.
pub const R_BE_PWR_MACID_PATH_BASE: u32 = 0xe500;
/// `reg.h:8401`.
pub const R_BE_PWR_OFST_LMTBF: u32 = 0x11a24;
/// `reg.h:8419`.
pub const R_BE_PWR_OFST_RULMT: u32 = 0x11a44;
/// `reg.h:8451`.
pub const R_BE_PWR_OFST_SW: u32 = 0x11ae8;
/// `reg.h:8406`.
pub const R_BE_PWR_RATE_CTRL: u32 = 0x11a2c;
/// `reg.h:8411`.
pub const R_BE_PWR_RATE_OFST_CTRL: u32 = 0x11a30;
/// `reg.h:8412`.
pub const R_BE_PWR_RATE_OFST_END: u32 = 0x11a38;
/// `reg.h:8397`.
pub const R_BE_PWR_REF_CTRL: u32 = 0x11a20;
/// `reg.h:8436`.
pub const R_BE_PWR_REG_CTRL: u32 = 0x11a50;
/// `reg.h:8447`.
pub const R_BE_PWR_RSSI_TARGET_LMT: u32 = 0x11a84;
/// `reg.h:8414`.
pub const R_BE_PWR_RULMT_END: u32 = 0x120e4;
/// `reg.h:8413`.
pub const R_BE_PWR_RULMT_START: u32 = 0x12048;
/// `reg.h:8463`.
pub const R_BE_PWR_RU_LMT: u32 = 0x12048;
/// `reg.h:8446`.
pub const R_BE_PWR_TH: u32 = 0x11a78;
/// `reg.h:8099`.
pub const R_BE_RCR: u32 = 0x11400;
/// `pci.h:1037`.
pub const R_BE_REG_PL1_ISR: u32 = 0x34b4;
/// `pci.h:1028`.
pub const R_BE_REG_PL1_MASK: u32 = 0x34b0;
/// `reg.h:8192`.
pub const R_BE_RESPBA_CAM_CTRL: u32 = 0x1143c;
/// `reg.h:8320`.
pub const R_BE_RESP_CSI_RESERVED_PAGE: u32 = 0x11810;
/// `reg.h:8340`.
pub const R_BE_RESP_IMR: u32 = 0x11884;
/// `reg.h:5794`.
pub const R_BE_RLSRPT0_CFG0: u32 = 0x9440;
/// `reg.h:5802`.
pub const R_BE_RLSRPT0_CFG1: u32 = 0x9444;
/// `pci.h:837`.
pub const R_BE_RPQ0_RXBD_IDX_V1: u32 = 0xb164;
/// `reg.h:7638`.
pub const R_BE_RSP_CHK_SIG: u32 = 0x11000;
/// `pci.h:1073`.
pub const R_BE_RXBD_RWPTR_CLR1_V1: u32 = 0xb018;
/// `pci.h:836`.
pub const R_BE_RXQ0_RXBD_IDX_V1: u32 = 0xb160;
/// `reg.h:7705`.
pub const R_BE_RXTRIG_TEST_USER_2: u32 = 0x110b0;
/// `pci.h:1040`.
pub const R_BE_RX_APPEND_MODE: u32 = 0x8920;
/// `reg.h:7462`.
pub const R_BE_RX_CTRL_1: u32 = 0x10c0c;
/// `reg.h:7381`.
pub const R_BE_RX_ERROR_FLAG_IMR: u32 = 0x10c04;
/// `reg.h:7568`.
pub const R_BE_RX_ERROR_FLAG_IMR_1: u32 = 0x10c88;
/// `reg.h:8267`.
pub const R_BE_RX_ERR_IMR: u32 = 0x114f8;
/// `reg.h:8147`.
pub const R_BE_RX_FLTR_OPT: u32 = 0x11420;
/// `reg.h:6008`.
pub const R_BE_RX_HDRTRNS: u32 = 0x9cc0;
/// `reg.h:8293`.
pub const R_BE_RX_PLCP_EXT_OPTION_1: u32 = 0x11514;
/// `reg.h:8221`.
pub const R_BE_RX_SR_CTRL: u32 = 0x1144a;
/// `reg.h:6940`.
pub const R_BE_SCHEDULE_ERR_IMR: u32 = 0x103e8;
/// `reg.h:4247`.
pub const R_BE_SCOREBOARD: u32 = 0xac;
/// `reg.h:4357`.
pub const R_BE_SECURE_BOOT_MALLOC_INFO: u32 = 0x184;
/// `reg.h:6023`.
pub const R_BE_SEC_ENG_CTRL: u32 = 0x9d00;
/// `reg.h:6072`.
pub const R_BE_SEC_ERROR_IMR: u32 = 0x9d2c;
/// `reg.h:6048`.
pub const R_BE_SEC_MPDU_PROC: u32 = 0x9d04;
/// `pci.h:1020`.
pub const R_BE_SER_PL1_CTRL: u32 = 0x34a8;
/// `reg.h:7148`.
pub const R_BE_SIFS_SETTING: u32 = 0x10824;
/// `reg.h:7134`.
pub const R_BE_SPECIAL_TX_SETTING: u32 = 0x10820;
/// `reg.h:6224`.
pub const R_BE_SS_CTRL: u32 = 0xa310;
/// `reg.h:4215`.
pub const R_BE_SYSON_FSM_MON: u32 = 0xa0;
/// `reg.h:3911`.
pub const R_BE_SYS_ADIE_PAD_PWR_CTRL: u32 = 0x18;
/// `reg.h:4348`.
pub const R_BE_SYS_CFG5: u32 = 0x170;
/// `reg.h:3856`.
pub const R_BE_SYS_CLK_CTRL: u32 = 0x8;
/// `reg.h:3811`.
pub const R_BE_SYS_ISO_CTRL: u32 = 0x0;
/// `reg.h:3876`.
pub const R_BE_SYS_PAGE_CLK_GATED: u32 = 0xc;
/// `reg.h:3828`.
pub const R_BE_SYS_PW_CTRL: u32 = 0x4;
/// `reg.h:4055`.
pub const R_BE_SYS_SDIO_CTRL: u32 = 0x70;
/// `reg.h:6986`.
pub const R_BE_TBTTERLYINT_CFG_P0: u32 = 0x1040e;
/// `reg.h:6990`.
pub const R_BE_TBTT_AGG_P0: u32 = 0x10412;
/// `reg.h:6972`.
pub const R_BE_TBTT_PROHIB_P0: u32 = 0x10404;
/// `reg.h:6883`.
pub const R_BE_TB_CHK_CCA_NAV: u32 = 0x103ac;
/// `reg.h:7108`.
pub const R_BE_TB_PPDU_CTRL: u32 = 0x1080c;
/// `reg.h:7714`.
pub const R_BE_TRXPTCL_ERROR_INDICA_MASK: u32 = 0x110bc;
/// `reg.h:7652`.
pub const R_BE_TRXPTCL_RESP_0: u32 = 0x11004;
/// `reg.h:7670`.
pub const R_BE_TRXPTCL_RESP_1: u32 = 0x11008;
/// `pci.h:1044`.
pub const R_BE_TXBD_RWPTR_CLR1: u32 = 0xb014;
/// `reg.h:6119`.
pub const R_BE_TXPKTCTL_B0_ERRFLAG_IMR: u32 = 0x9f78;
/// `reg.h:6104`.
pub const R_BE_TXPKTCTL_B0_PRELD_CFG0: u32 = 0x9f48;
/// `reg.h:6115`.
pub const R_BE_TXPKTCTL_B0_PRELD_CFG1: u32 = 0x9f4c;
/// `reg.h:6159`.
pub const R_BE_TXPKTCTL_B1_ERRFLAG_IMR: u32 = 0x9fb8;
/// `reg.h:6149`.
pub const R_BE_TXPKTCTL_B1_PRELD_CFG0: u32 = 0x9f88;
/// `reg.h:6155`.
pub const R_BE_TXPKTCTL_B1_PRELD_CFG1: u32 = 0x9f8c;
/// `reg.h:6097`.
pub const R_BE_TXPKTCTL_MPDUINFO_CFG: u32 = 0x9f10;
/// `reg.h:7156`.
pub const R_BE_TXRATE_CHK: u32 = 0x10828;
/// `reg.h:7492`.
pub const R_BE_TX_ERROR_FLAG_IMR: u32 = 0x10c70;
/// `reg.h:6629`.
pub const R_BE_TX_SUB_BAND_VALUE: u32 = 0x10088;
/// `reg.h:6630`.
pub const R_BE_TX_SUB_BAND_VALUE_C1: u32 = 0x14088;
/// `reg.h:4554`.
pub const R_BE_UDM0: u32 = 0x1f0;
/// `reg.h:4566`.
pub const R_BE_UDM1: u32 = 0x1f4;
/// `reg.h:4573`.
pub const R_BE_UDM2: u32 = 0x1f8;
/// `reg.h:4530`.
pub const R_BE_WCPU_FW_CTRL: u32 = 0x1e0;
/// `reg.h:5580`.
pub const R_BE_WDE_ERR1_IMR: u32 = 0x8cc0;
/// `reg.h:5474`.
pub const R_BE_WDE_ERR_IMR: u32 = 0x8c38;
/// `reg.h:5464`.
pub const R_BE_WDE_PKTBUF_CFG: u32 = 0x8c08;
/// `reg.h:5560`.
pub const R_BE_WDE_QTA0_CFG: u32 = 0x8c40;
/// `reg.h:5564`.
pub const R_BE_WDE_QTA1_CFG: u32 = 0x8c44;
/// `reg.h:5568`.
pub const R_BE_WDE_QTA2_CFG: u32 = 0x8c48;
/// `reg.h:5572`.
pub const R_BE_WDE_QTA3_CFG: u32 = 0x8c4c;
/// `reg.h:5576`.
pub const R_BE_WDE_QTA4_CFG: u32 = 0x8c50;
/// `reg.h:5756`.
pub const R_BE_WDRLS_CFG: u32 = 0x9408;
/// `reg.h:5762`.
pub const R_BE_WDRLS_ERR_IMR: u32 = 0x9430;
/// `reg.h:4761`.
pub const R_BE_WDT_AR_TMR: u32 = 0x3144;
/// `reg.h:4762`.
pub const R_BE_WDT_AW_TMR: u32 = 0x3150;
/// `reg.h:4766`.
pub const R_BE_WDT_B_TMR: u32 = 0x3164;
/// `reg.h:4767`.
pub const R_BE_WDT_R_TMR: u32 = 0x316c;
/// `reg.h:4764`.
pub const R_BE_WDT_W_TMR: u32 = 0x315c;
/// `reg.h:4763`.
pub const R_BE_WLAN_WDT_TMR: u32 = 0x3054;
/// `reg.h:4670`.
pub const R_BE_WLAN_XTAL_SI_CTRL: u32 = 0x270;
/// `reg.h:4170`.
pub const R_BE_WLLPS_CTRL: u32 = 0x90;
/// `reg.h:4192`.
pub const R_BE_WLRESUME_CTRL: u32 = 0x94;
/// `reg.h:4032`.
pub const R_BE_WL_BT_PWR_CTRL: u32 = 0x68;
/// `reg.h:7897`.
pub const R_BE_WMAC_ACK_BA_RESP_EHT_LEG_PUNC: u32 = 0x11208;
/// `reg.h:7877`.
pub const R_BE_WMAC_ACK_BA_RESP_HE: u32 = 0x11204;
/// `reg.h:7855`.
pub const R_BE_WMAC_ACK_BA_RESP_LEGACY: u32 = 0x11200;
/// `reg.h:7695`.
pub const R_BE_WMAC_NAV_CTL: u32 = 0x11080;
/// `reg.h:6606`.
pub const R_BE_WMAC_RFMOD: u32 = 0x10010;
/// `reg.h:7619`.
pub const R_BE_WMTX_MOREDATA_TSFT_STMP_CTL: u32 = 0x10e08;
/// `reg.h:7629`.
pub const R_BE_WMTX_TCR_BE_4: u32 = 0x10e2c;
/// `reg.h:6416`.
pub const R_BE_WP_PAGE_CTRL1: u32 = 0xb7a4;
/// `reg.h:6424`.
pub const R_BE_WP_PAGE_CTRL2: u32 = 0xb7a8;
/// `reg.h:9410`.
pub const R_BKOFF_A: u32 = 0x40e0;
/// `reg.h:9473`.
pub const R_BKOFF_B: u32 = 0x44e0;
/// `reg.h:9947`.
pub const R_BK_FC0INV: u32 = 0x6758;
/// `reg.h:9776`.
pub const R_BMODE_PDTH_EN_V2: u32 = 0x6718;
/// `reg.h:9772`.
pub const R_BMODE_PDTH_V2: u32 = 0x6708;
/// `reg.h:8820`.
pub const R_BRK_EHT: u32 = 0x474;
/// `reg.h:8828`.
pub const R_BRK_HE: u32 = 0x480;
/// `reg.h:8817`.
pub const R_BRK_R: u32 = 0x418;
/// `reg.h:8822`.
pub const R_BRK_RXEHT: u32 = 0x478;
/// `reg.h:3660`.
pub const R_BTC_COEX_WL_REQ_BE: u32 = 0xe324;
/// `coex.h:162`.
pub const R_BTC_ZB_BREAK_TBL: u32 = 0xe350;
/// `coex.h:160`.
pub const R_BTC_ZB_COEX_TBL_0: u32 = 0xe328;
/// `coex.h:161`.
pub const R_BTC_ZB_COEX_TBL_1: u32 = 0xe32c;
/// `reg.h:9420`.
pub const R_BT_RXBY_WBADC_A: u32 = 0x4160;
/// `reg.h:9481`.
pub const R_BT_RXBY_WBADC_B: u32 = 0x4560;
/// `reg.h:9422`.
pub const R_BT_SHARE_A: u32 = 0x4164;
/// `reg.h:9483`.
pub const R_BT_SHARE_B: u32 = 0x4564;
/// `reg.h:9949`.
pub const R_CCK_FC0INV: u32 = 0x675c;
/// `reg.h:9945`.
pub const R_CCK_RPL_OFST: u32 = 0x6750;
/// `reg.h:8910`.
pub const R_CCX: u32 = 0xc00;
/// `reg.h:10183`.
pub const R_CFIR_LUT: u32 = 0x8154;
/// `reg.h:10184`.
pub const R_CFIR_LUT_C1: u32 = 0x8254;
/// `reg.h:8782`.
pub const R_CHINFO_DATA: u32 = 0xc0;
/// `reg.h:9751`.
pub const R_CHINFO_ELM_SRC: u32 = 0x4d84;
/// `reg.h:8776`.
pub const R_CHINFO_SEG: u32 = 0xb4;
/// `reg.h:9754`.
pub const R_CHINFO_TYPE_SCAL: u32 = 0x4d88;
/// `reg.h:9022`.
pub const R_CLK_GCK: u32 = 0x1008;
/// `reg.h:10155`.
pub const R_COEF_SEL: u32 = 0x8104;
/// `reg.h:10156`.
pub const R_COEF_SEL_C1: u32 = 0x8204;
/// `reg.h:9019`.
pub const R_CTLTOP: u32 = 0x1008;
/// `reg.h:9917`.
pub const R_DAC_CLK: u32 = 0x625c;
/// `reg.h:9957`.
pub const R_DBCC: u32 = 0x6b48;
/// `reg.h:10002`.
pub const R_DBCC_FA: u32 = 0x703c;
/// `reg.h:9919`.
pub const R_DCFO_OPT_BE: u32 = 0x6260;
/// `reg.h:9914`.
pub const R_DCFO_WEIGHT_BE: u32 = 0x6244;
/// `reg.h:8779`.
pub const R_DFS_FFT_CG: u32 = 0xb8;
/// `reg.h:8769`.
pub const R_EMLSR: u32 = 0x44;
/// `reg.h:8825`.
pub const R_EN_SND_WO_NDP: u32 = 0x47c;
/// `reg.h:8826`.
pub const R_EN_SND_WO_NDP_C1: u32 = 0x147c;
/// `reg.h:9959`.
pub const R_FC0: u32 = 0x6b4c;
/// `reg.h:9962`.
pub const R_FC0INV_SBW: u32 = 0x6b50;
/// `reg.h:9426`.
pub const R_FORCE_FIR_A: u32 = 0x418c;
/// `reg.h:9489`.
pub const R_FORCE_FIR_B: u32 = 0x458c;
/// `reg.h:10428`.
pub const R_GAIN_MAP0: u32 = 0xe44c;
/// `reg.h:10430`.
pub const R_GAIN_MAP1: u32 = 0xe54c;
/// `reg.h:8972`.
pub const R_GNT_BT_WGT_EN: u32 = 0xc6c;
/// `reg.h:10432`.
pub const R_GOTX_IQKDPK_C0: u32 = 0xe464;
/// `reg.h:10434`.
pub const R_GOTX_IQKDPK_C1: u32 = 0xe564;
/// `reg.h:8939`.
pub const R_IFS_COUNTER: u32 = 0xc28;
/// `reg.h:8945`.
pub const R_IFS_T1: u32 = 0xc2c;
/// `reg.h:8950`.
pub const R_IFS_T2: u32 = 0xc30;
/// `reg.h:8955`.
pub const R_IFS_T3: u32 = 0xc34;
/// `reg.h:8960`.
pub const R_IFS_T4: u32 = 0xc38;
/// `reg.h:8967`.
pub const R_IOQ_IQK_DPK: u32 = 0xc60;
/// `reg.h:9340`.
pub const R_IQKDPK_HC: u32 = 0x2ab8;
/// `reg.h:10437`.
pub const R_IQK_DPK_PRST: u32 = 0xe4ac;
/// `reg.h:10439`.
pub const R_IQK_DPK_PRST_C1: u32 = 0xe5ac;
/// `reg.h:8974`.
pub const R_IQK_DPK_RST: u32 = 0xc6c;
/// `reg.h:8976`.
pub const R_IQK_DPK_RST_C1: u32 = 0x1c6c;
/// `reg.h:9467`.
pub const R_LNA_OP: u32 = 0x44b0;
/// `reg.h:9469`.
pub const R_LNA_TIA: u32 = 0x44bc;
/// `reg.h:8851`.
pub const R_MAC_PIN_SEL: u32 = 0x734;
/// `reg.h:8892`.
pub const R_MAC_SEL: u32 = 0x9a4;
/// `reg.h:9978`.
pub const R_MAG_A: u32 = 0x6bf4;
/// `reg.h:9980`.
pub const R_MAG_AB: u32 = 0x6bf8;
/// `reg.h:9942`.
pub const R_MGAIN_BIAS: u32 = 0x672c;
/// `reg.h:9406`.
pub const R_OP1DB1_A: u32 = 0x40bc;
/// `reg.h:9404`.
pub const R_OP1DB_A: u32 = 0x40b0;
/// `reg.h:10447`.
pub const R_P0_TXPWRB_BE: u32 = 0xe61c;
/// `reg.h:10448`.
pub const R_P1_TXPWRB_BE: u32 = 0xe71c;
/// `reg.h:9926`.
pub const R_PCOEFF01: u32 = 0x6684;
/// `reg.h:9928`.
pub const R_PCOEFF23: u32 = 0x6688;
/// `reg.h:9930`.
pub const R_PCOEFF45: u32 = 0x668c;
/// `reg.h:9932`.
pub const R_PCOEFF67: u32 = 0x6690;
/// `reg.h:9934`.
pub const R_PCOEFF89: u32 = 0x6694;
/// `reg.h:9936`.
pub const R_PCOEFFAB: u32 = 0x6698;
/// `reg.h:9938`.
pub const R_PCOEFFCD: u32 = 0x669c;
/// `reg.h:9940`.
pub const R_PCOEFFEF: u32 = 0x66a0;
/// `reg.h:8986`.
pub const R_PD_ARBITER_OFF: u32 = 0xc80;
/// `reg.h:8965`.
pub const R_PD_CTRL: u32 = 0xc3c;
/// `reg.h:8859`.
pub const R_PHY_STS_BITMAP_ADDR_START: u32 = 0x73c;
/// `reg.h:8878`.
pub const R_PHY_STS_BITMAP_EHT: u32 = 0x788;
/// `reg.h:8854`.
pub const R_PLCP_HISTOGRAM: u32 = 0x738;
/// `reg.h:8883`.
pub const R_PMAC_GNT: u32 = 0x980;
/// `pci.h:149`.
pub const R_RAC_DIRECT_OFFSET_BE_LANE0_G1: u32 = 0x3800;
/// `pci.h:151`.
pub const R_RAC_DIRECT_OFFSET_BE_LANE0_G2: u32 = 0x3900;
/// `reg.h:8839`.
pub const R_RSTB_ASYNC: u32 = 0x704;
/// `reg.h:9416`.
pub const R_RXBY_WBADC_A: u32 = 0x40f4;
/// `reg.h:9479`.
pub const R_RXBY_WBADC_B: u32 = 0x44f4;
/// `reg.h:8832`.
pub const R_RXCCA_BE1: u32 = 0x520;
/// `reg.h:9748`.
pub const R_S0S1_CSI_WGT: u32 = 0x4d34;
/// `reg.h:9976`.
pub const R_SC_CORNER: u32 = 0x6b70;
/// `reg.h:9951`.
pub const R_SEG0R_EDCCA_LVL_BE: u32 = 0x69ec;
/// `reg.h:9633`.
pub const R_SEG0R_PD_V2: u32 = 0x6a74;
/// `reg.h:9953`.
pub const R_SEG0R_PPDU_LVL_BE: u32 = 0x69f0;
/// `reg.h:9955`.
pub const R_SEGSND: u32 = 0x6a14;
/// `reg.h:9972`.
pub const R_SLOPE: u32 = 0x6b6c;
/// `reg.h:8774`.
pub const R_SPOOF_CG: u32 = 0xb4;
/// `reg.h:9995`.
pub const R_SU_PUNC: u32 = 0x6c08;
/// `reg.h:10459`.
pub const R_TSSI_K_P0: u32 = 0xe6a0;
/// `reg.h:10270`.
pub const R_TSSI_K_RF1_P0: u32 = 0xbc28;
/// `reg.h:10444`.
pub const R_TSSI_PWR_P0: u32 = 0xe610;
/// `reg.h:10445`.
pub const R_TSSI_PWR_P1: u32 = 0xe710;
/// `reg.h:10456`.
pub const R_TXAGC_REF_DBM_P0: u32 = 0xe628;
/// `reg.h:10267`.
pub const R_TXAGC_REF_DBM_RF1_P0: u32 = 0xbc04;
/// `reg.h:9922`.
pub const R_TXFCTR: u32 = 0x627c;
/// `reg.h:8981`.
pub const R_TXGATING: u32 = 0xc74;
/// `reg.h:10442`.
pub const R_TXPWR_RSTA: u32 = 0xe60c;
/// `reg.h:10461`.
pub const R_TXPWR_RSTB: u32 = 0xe70c;
/// `reg.h:8983`.
pub const R_TXRFC: u32 = 0xc7c;
/// `reg.h:8984`.
pub const R_TXRFC_C1: u32 = 0x1c7c;
/// `reg.h:9924`.
pub const R_TXSCALE: u32 = 0x6284;
/// `reg.h:8994`.
pub const R_TX_COLLISION_T2R_ST_BE: u32 = 0xcc8;
/// `reg.h:8992`.
pub const R_UDP_COEEF: u32 = 0xcbc;
/// `reg.h:8834`.
pub const R_UPD_CLK_ADC: u32 = 0x700;
/// `reg.h:2263`.
pub const SCH_PREBKF_24US: u32 = 0x18;
/// `reg.h:2586`.
pub const S_AX_CTS2S_TH_1K: u32 = 0x4;
/// `reg.h:2577`.
pub const S_AX_CTS2S_TH_SEC_256B: u32 = 0x1;
/// `mac.h:614`.
pub const S_AX_PLE_PAGE_SEL_128: u32 = 0x1;
/// `reg.h:2695`.
pub const S_AX_PTCL_TO_2MS: u32 = 0x3f;
/// `mac.h:605`.
pub const S_AX_WDE_PAGE_SEL_64: u32 = 0x0;
/// `reg.h:8206`.
pub const S_BE_BACAM_RST_ALL: u32 = 0x2;
/// `reg.h:8204`.
pub const S_BE_BACAM_RST_DONE: u32 = 0x0;
/// `reg.h:6294`.
pub const S_BE_DMA_MOD_PCIE_NO_DATA_CPU: u32 = 0x0;
/// `reg.h:7687`.
pub const S_BE_MACLBK_PLCP_DLY_DEF: u32 = 0x28;
/// `reg.h:6634`.
pub const S_BE_TXSB_160M_0: u32 = 0x0;
/// `reg.h:6635`.
pub const S_BE_TXSB_160M_1: u32 = 0x1;
/// `reg.h:6647`.
pub const S_BE_TXSB_20M_2: u32 = 0x2;
/// `reg.h:6645`.
pub const S_BE_TXSB_20M_8: u32 = 0x8;
/// `reg.h:6642`.
pub const S_BE_TXSB_40M_1: u32 = 0x1;
/// `reg.h:6643`.
pub const S_BE_TXSB_40M_4: u32 = 0x4;
/// `reg.h:6637`.
pub const S_BE_TXSB_80M_0: u32 = 0x0;
/// `reg.h:6638`.
pub const S_BE_TXSB_80M_2: u32 = 0x2;
/// `reg.h:5812`.
pub const S_BE_WDRLS_FLTR_LIFTIM: u32 = 0x4;
/// `reg.h:5813`.
pub const S_BE_WDRLS_FLTR_MACID: u32 = 0x8;
/// `reg.h:5811`.
pub const S_BE_WDRLS_FLTR_RTYLMT: u32 = 0x2;
/// `reg.h:5810`.
pub const S_BE_WDRLS_FLTR_TXOK: u32 = 0x1;
/// `reg.h:1836`.
pub const TRXCFG_MPDU_PROC_CUT_CTRL: u32 = 0x10e05f0;
/// `reg.h:6015`.
pub const TRXCFG_MPDU_PROC_RX_HDR_CONV: u32 = 0x0;
/// `reg.h:8115`.
pub const TRXCFG_RMAC_CCA_TO: u32 = 0x20;
/// `reg.h:8117`.
pub const TRXCFG_RMAC_DATA_TO: u32 = 0xf;
/// `mac.h:599`.
pub const TRXCFG_WAIT_CNT: u32 = 0x7d0;
/// `reg.h:1389`.
pub const WDE_MGN_INI_RDY: u32 = 0x3;
/// `reg.h:5799`.
pub const WDRLS_DEST_QID_POH: u32 = 0x1;
/// `reg.h:4229`.
pub const WLAN_FSM_IDLE: u32 = 0x0;
/// `reg.h:4226`.
pub const WLAN_FSM_MASK: u32 = 0xffffff;
/// `reg.h:4227`.
pub const WLAN_FSM_SET: u32 = 0x4000000;
/// `reg.h:4228`.
pub const WLAN_FSM_STATE_MASK: u32 = 0x1ff;
/// `reg.h:7469`.
pub const WLCPU_RXCH2_QID: u32 = 0xa;
/// `reg.h:3069`.
pub const WMAC_SPEC_SIFS_CCK: u32 = 0xa;
/// `reg.h:7667`.
pub const WMAC_SPEC_SIFS_OFDM_1115E: u32 = 0x11;
/// `mac.h:1650`.
pub const XTAL_SC_XI_MASK: u32 = 0xff;
/// `mac.h:1652`.
pub const XTAL_SC_XO_MASK: u32 = 0xff;
/// `mac.h:1681`.
pub const XTAL_SI_ANAPAR_WL: u32 = 0x90;
/// `mac.h:1693`.
pub const XTAL_SI_APBT: u32 = 0xd1;
/// `mac.h:1697`.
pub const XTAL_SI_CHIP_ID_H: u32 = 0xfe;
/// `mac.h:1696`.
pub const XTAL_SI_CHIP_ID_L: u32 = 0xfd;
/// `reg.h:275`.
pub const XTAL_SI_NORMAL_READ: u32 = 0x1;
/// `reg.h:274`.
pub const XTAL_SI_NORMAL_WRITE: u32 = 0x0;
/// `mac.h:1694`.
pub const XTAL_SI_PLL: u32 = 0xe0;
/// `mac.h:1695`.
pub const XTAL_SI_PLL_1: u32 = 0xe1;
/// `mac.h:1690`.
pub const XTAL_SI_SRAM_CTRL: u32 = 0xa1;
/// `mac.h:1691`.
pub const XTAL_SI_SRAM_DIS: u32 = 0x2;
/// `mac.h:1675`.
pub const XTAL_SI_WL_RFC_S0: u32 = 0x80;
/// `mac.h:1678`.
pub const XTAL_SI_WL_RFC_S1: u32 = 0x81;
/// `mac.h:1664`.
pub const XTAL_SI_XREF_RF1: u32 = 0x2d;
/// `mac.h:1665`.
pub const XTAL_SI_XREF_RF2: u32 = 0x2e;
/// `mac.h:1659`.
pub const XTAL_SI_XTAL_PLL: u32 = 0x16;
/// `mac.h:1649`.
pub const XTAL_SI_XTAL_SC_XI: u32 = 0x4;
/// `mac.h:1651`.
pub const XTAL_SI_XTAL_SC_XO: u32 = 0x5;
