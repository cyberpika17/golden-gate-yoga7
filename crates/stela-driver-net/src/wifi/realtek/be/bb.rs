// SPDX-License-Identifier: GPL-2.0 OR BSD-3-Clause
// Copyright(c) 2023  Realtek Corporation
//! RTL8922AE baseband steps, from `rtw8922a.c`: [`preinit`] is
//! `rtw89_chip_bb_preinit` for both PHYs, which readies the baseband's own
//! microcontroller for the firmware download that includes it.
use super::regs::*;
use crate::wifi::realtek::ax::io::{AxError, AxIo, field32};

/// `rtw8922a_edcca_regs.edcca_level`.
pub const EDCCA_LEVEL: u32 = R_SEG0R_EDCCA_LVL_BE;

/// `bb_mcu0_init_reg`, which `bb_mcu1_init_reg` repeats.
const MCU_INIT: [(u32, u32); 10] = [
    (0x6990, 0),
    (0x6994, 0),
    (0x6998, 0),
    (0x6820, 0xFFFF_FFFE),
    (0x6800, 0xC000_0FFE),
    (0x6808, 0x7654_3210),
    (0x6814, 0xBFBF_B000),
    (0x6818, 0x0478_C009),
    (0x6800, 0xC000_0FFF),
    (0x6820, 0xFFFF_FFFF),
];
/// Where `rtw89_bbmcu_write32` finds the second PHY's.
const MCU1_OFFSET: u32 = 0x2_0000;

/// `rtw8922a_bb_preinit` for PHY 0, then PHY 1.
pub fn preinit<I: AxIo + ?Sized>(io: &mut I) -> Result<(), AxError> {
    for (dmac, global, reset, boot, ready, offset) in [
        (
            B_BE_DMAC_BB_PHY0_MASK,
            B_BE_FEN_BB_IP_RSTN,
            B_BE_FEN_BBPLAT_RSTB,
            B_BE_BOOT_RDY0,
            0,
            0,
        ),
        (
            B_BE_DMAC_BB_PHY1_MASK,
            B_BE_FEN_BB1_IP_RSTN,
            B_BE_FEN_BB1PLAT_RSTB,
            B_BE_BOOT_RDY1,
            1,
            MCU1_OFFSET,
        ),
    ] {
        field32(io, R_BE_DMAC_SYS_CR32B, dmac, 0x7FF9)?;
        for (mask, value) in [(global, 0), (reset, 0), (global, 1), (boot, ready)] {
            field32(io, R_BE_FEN_RST_ENABLE, mask, value)?;
        }
        field32(io, R_BE_MEM_PWR_CTRL, B_BE_MEM_BBMCU0_DS_V1, 0)?;
        io.delay_us(1);
        for (reg, value) in MCU_INIT {
            io.write32(RTW89_BBMCU_ADDR_OFFSET + offset + reg, value)?;
        }
    }
    Ok(())
}
