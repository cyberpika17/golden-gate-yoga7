// SPDX-License-Identifier: GPL-2.0 OR BSD-3-Clause
// Copyright(c) 2023  Realtek Corporation
//! RTL8922AE baseband and radio start-up after the firmware runs, from
//! `phy.c`, `phy_be.c`, `rtw8922a.c` and `rtw8922a_rfk.c`: the firmware
//! file's baseband, gain, radio and calibration-engine tables, the settings
//! that follow them, the TX power block and the synthesizers. Linux starts
//! this chip with both PHYs on (`dbcc_en`), so every step here does too.
//!
//! No channel, TX power table, calibration or tracking is here.
use super::power::{xtal_si_read, xtal_si_write};
use super::regs::*;
use super::{CHIP_CAV, efuse::Trims};
use crate::wifi::realtek::ax::{
    elements::Reg2,
    io::{self, AxError, AxIo, field32, set32},
    phy_table::{self, BB_GAIN, BB_REG, RADIO_A, RADIO_B, RF_NCTL},
};
use alloc::{boxed::Box, vec::Vec};

/// `rtw89_phy_gen_be.cr_base`.
const CR_BASE: u32 = 0x2_0000;
/// `rf_base_addr`.
const RF_BASE: [u32; 2] = [0xE000, 0xF000];
/// `BYPASS_CR_DATA`: a table entry that writes nothing.
const BYPASS_CR_DATA: u32 = 0xBABE_CAFE;
/// `support_macid_num`.
const MAC_IDS: u32 = 32;
/// `RTW89_H2C_RF_PAGE_SIZE` words in each of `RTW89_H2C_RF_PAGE_NUM` pages.
const RF_WORDS: usize = 500 * 3;

/// One of the chip's two PHYs; radio paths A and B use the same numbers.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Phy {
    Zero,
    One,
}
pub(super) const PHYS: [Phy; 2] = [Phy::Zero, Phy::One];

/// `rtw89_phy0_phy1_offset_be`, over the CR base: where `phy`'s copy of
/// baseband register `addr` is.
pub const fn at(phy: Phy, addr: u32) -> u32 {
    let own = matches!(
        addr >> 8,
        0x4..=0xF | 0x20..=0x2B | 0x40..=0x4F | 0x60..=0x6F | 0xE4..=0xE5 | 0xE8..=0xED
    );
    let offset = if own && matches!(phy, Phy::One) {
        0x1000
    } else {
        0
    };
    addr.wrapping_add(CR_BASE + offset)
}

/// `rtw89_phy_write32_mask`.
pub(super) fn bb<I: AxIo + ?Sized>(
    io: &mut I,
    addr: u32,
    mask: u32,
    value: u32,
) -> Result<(), AxError> {
    field32(io, at(Phy::Zero, addr), mask, value)
}

/// `rtw89_phy_write32_idx`: `phy`'s own copy of the register.
pub(super) fn own<I: AxIo + ?Sized>(
    io: &mut I,
    phy: Phy,
    addr: u32,
    mask: u32,
    value: u32,
) -> Result<(), AxError> {
    field32(io, at(phy, addr), mask, value)
}

/// `rtw89_phy_read32_idx`.
pub(super) fn read_own<I: AxIo + ?Sized>(
    io: &mut I,
    phy: Phy,
    addr: u32,
    mask: u32,
) -> Result<u32, AxError> {
    Ok((io.read32(at(phy, addr))? & mask) >> mask.trailing_zeros())
}

/// `rtw89_phy_read32_mask`.
pub(super) fn read_bb<I: AxIo + ?Sized>(io: &mut I, addr: u32, mask: u32) -> Result<u32, AxError> {
    Ok((io.read32(at(Phy::Zero, addr))? & mask) >> mask.trailing_zeros())
}

/// `rtw89_phy_set_phy_regs`: both PHYs.
pub(super) fn both<I: AxIo + ?Sized>(
    io: &mut I,
    addr: u32,
    mask: u32,
    value: u32,
) -> Result<(), AxError> {
    for phy in PHYS {
        field32(io, at(phy, addr), mask, value)?;
    }
    Ok(())
}

/// `rtw89_phy_config_bb_reg`.
fn table_entry<I: AxIo + ?Sized>(
    io: &mut I,
    phy: Phy,
    addr: u32,
    data: u32,
) -> Result<(), AxError> {
    match addr {
        0xFE => io.delay_us(50_000),
        0xFD => io.delay_us(5_000),
        0xFC => io.delay_us(1_000),
        0xFB => io.delay_us(50),
        0xFA => io.delay_us(5),
        0xF9 => io.delay_us(1),
        _ if data == BYPASS_CR_DATA => {}
        _ => io.write32(at(phy, addr), data)?,
    }
    Ok(())
}

/// `rtw89_phy_read_full_rf_v2_a`; Linux reads an unanswered register as
/// `INV_RF_DATA` and goes on, which here is the timeout.
fn read_serial<I: AxIo + ?Sized>(io: &mut I, path: Phy, addr: u32) -> Result<u32, AxError> {
    let bank = path as u32 * 0x100;
    let (command, answer) = (CR_BASE + 0x2ADC + bank, CR_BASE + 0x2C24 + bank);
    field32(io, command, B_HWSI_ADD_CTL_MASK, 1)?;
    io::poll32_atomic(io, answer, B_HWSI_VAL_BUSY, 0, 1, 3_800)?;
    field32(io, command, B_HWSI_ADD_MASK, addr)?;
    field32(io, command, B_HWSI_ADD_RD, 1)?;
    io.delay_us(2);
    let done = io::poll32_atomic(io, answer, B_HWSI_VAL_RDONE, B_HWSI_VAL_RDONE, 1, 3_800);
    let value = match done {
        Ok(()) => io.read32(answer).map(|v| v & RFREG_MASK),
        Err(error) => Err(error),
    };
    field32(io, command, B_HWSI_ADD_POLL_MASK, 0)?;
    value
}

/// `rtw89_phy_read_rf_v2`, whole register: bit 16 of the address picks the
/// memory-mapped half, the rest goes over the serial link.
pub fn read_rf<I: AxIo + ?Sized>(io: &mut I, path: Phy, addr: u32) -> Result<u32, AxError> {
    if addr & RTW89_RF_ADDR_ADSEL_MASK != 0 {
        let direct = CR_BASE + RF_BASE[path as usize] + ((addr & 0xFF) << 2);
        return Ok(io.read32(direct)? & RFREG_MASK);
    }
    read_serial(io, path, addr)
}

/// `rtw89_phy_write_rf_v2`.
pub fn write_rf<I: AxIo + ?Sized>(
    io: &mut I,
    path: Phy,
    addr: u32,
    mask: u32,
    value: u32,
) -> Result<(), AxError> {
    if addr & RTW89_RF_ADDR_ADSEL_MASK != 0 {
        let direct = CR_BASE + RF_BASE[path as usize] + ((addr & 0xFF) << 2);
        field32(io, direct, mask & RFREG_MASK, value)?;
        io.delay_us(1);
        return Ok(());
    }
    let value = if mask == RFREG_MASK {
        value
    } else {
        read_serial(io, path, addr)? & !mask | value << mask.trailing_zeros() & mask
    };
    let bank = path as u32 * 0x100;
    io::poll32_atomic(io, CR_BASE + 0x2C24 + bank, B_HWSI_VAL_BUSY, 0, 1, 3_800)?;
    io.write32(
        CR_BASE + 0x2AE0 + bank,
        addr & B_HWSI_DATA_ADDR | value << 8 & B_HWSI_DATA_VAL,
    )
}

/// `RTW89_BB_GAIN_BAND_NR_BE`: 2.4 GHz, three of 5 GHz, eight of 6 GHz.
pub const GAIN_BANDS: usize = 12;

/// One band's gains on one path for 20/40 MHz ([0]) and wider ([1])
/// channels.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Stage {
    pub lna: [i8; 7],
    pub tia: [i8; 2],
    pub lna_op1db: [i8; 7],
    pub tia_lna_op1db: [i8; 8],
}

/// `rtw89_phy_bb_gain_info_be`, by band then path.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Gain {
    pub stage: [[[Stage; 2]; 2]; GAIN_BANDS],
    pub rpl_20: [[i8; 2]; GAIN_BANDS],
    pub rpl_40: [[[i8; 2]; 2]; GAIN_BANDS],
    pub rpl_80: [[[i8; 4]; 2]; GAIN_BANDS],
    pub rpl_160: [[[i8; 8]; 2]; GAIN_BANDS],
}

impl Gain {
    /// `rtw89_phy_config_bb_gain_be` for an entry that only fills memory.
    /// What Linux warns of or passes over is left out.
    fn store(&mut self, addr: u32, data: u32) {
        let [kind, path_bw, band, config] = addr.to_le_bytes();
        let (path, wide) = (usize::from(path_bw & 0xF), usize::from(path_bw >> 4));
        let band = usize::from(band);
        let stage = &mut self.stage[band][path][wide];
        let cells: &mut [i8] = match (config, kind) {
            (0, 0) => &mut stage.lna[..4],
            (0, 1) => &mut stage.lna[4..],
            (0, 2) => &mut stage.tia,
            (3, 0) => &mut stage.lna_op1db[..4],
            (3, 1) => &mut stage.lna_op1db[4..],
            (3, 2) => &mut stage.tia_lna_op1db[..4],
            (3, 3) => &mut stage.tia_lna_op1db[4..],
            (1, _) => match (kind >> 4, kind & 0xF) {
                (0, _) => core::slice::from_mut(&mut self.rpl_20[band][path]),
                (1, _) => &mut self.rpl_40[band][path],
                (2, _) => &mut self.rpl_80[band][path],
                (3, 0) => &mut self.rpl_160[band][path][..4],
                (3, _) => &mut self.rpl_160[band][path][4..],
                _ => return,
            },
            _ => return,
        };
        for (cell, byte) in cells.iter_mut().zip(data.to_le_bytes()) {
            *cell = byte as i8;
        }
    }
}

/// `rtw89_phy_init_bb_reg`: the baseband table for each PHY, then the gain
/// table. The chip has no TX power unit step, and its `bb_reset` is empty.
pub fn init_baseband<I: AxIo + ?Sized>(
    io: &mut I,
    baseband: &Reg2<'_>,
    gains: &Reg2<'_>,
    rfe: u8,
    cut: u8,
) -> Result<Box<Gain>, AxError> {
    for phy in PHYS {
        phy_table::apply(baseband, BB_REG, rfe, cut, &mut |addr, data| {
            table_entry(io, phy, addr, data)
        })?;
    }
    let mut gain = Box::<Gain>::default();
    phy_table::apply(gains, BB_GAIN, rfe, cut, &mut |addr, data| {
        let [_, path_bw, band, config] = addr.to_le_bytes();
        if path_bw >> 4 > 1
            || usize::from(band) >= GAIN_BANDS
            || path_bw & 0xF > 1
            || (0xF9..=0xFE).contains(&addr)
        {
            return Ok(());
        }
        if config == 15 {
            return bb(io, addr & 0xF_FFFF, MASKHWORD, data);
        }
        gain.store(addr, data);
        Ok(())
    })?;
    Ok(gain)
}

/// `rtw89_chip_bb_postinit`: `rtw8922a_bb_postinit` for each PHY.
pub fn post_init<I: AxIo + ?Sized>(io: &mut I) -> Result<(), AxError> {
    for phy in PHYS {
        // PHY 1's processor was marked ready before the download.
        if phy == Phy::Zero {
            set32(io, R_BE_FEN_RST_ENABLE, B_BE_BOOT_RDY0)?;
        }
        let run = match phy {
            Phy::Zero => B_BE_FEN_BBPLAT_RSTB,
            Phy::One => B_BE_FEN_BB1PLAT_RSTB,
        };
        set32(io, R_BE_FEN_RST_ENABLE, run)?;
        set32(io, at(Phy::Zero, R_BBCLK), B_CLK_640M)?;
        io::clear32(io, at(Phy::Zero, R_TXSCALE), B_TXFCTR_EN)?;
        for (reg, mask, value) in [
            (R_TXFCTR, B_TXFCTR_THD, 0x200),
            (R_SLOPE, B_EHT_RATE_TH, 0xA),
            (R_BEDGE, B_HE_RATE_TH, 0xA),
            (R_BEDGE2, B_HT_VHT_TH, 0xAAA),
            (R_BEDGE, B_EHT_MCS14, 1),
            (R_BEDGE2, B_EHT_MCS15, 1),
            (R_BEDGE3, B_EHTTB_EN, 0),
            (R_BEDGE3, B_HEERSU_EN, 0),
            (R_BEDGE3, B_HEMU_EN, 0),
            (R_BEDGE3, B_TB_EN, 0),
            (R_SU_PUNC, B_SU_PUNC_EN, 1),
            (R_BEDGE5, B_HWGEN_EN, 1),
            (R_BEDGE5, B_PWROFST_COMP, 1),
            (R_MAG_AB, B_BY_SLOPE, 1),
            (R_MAG_A, B_MGA_AEND, 0xE0),
            (R_MAG_AB, B_MAG_AB, 0xE0_C000),
            (R_SLOPE, B_SLOPE_A, 0x3FE0),
            (R_SLOPE, B_SLOPE_B, 0x3FE0),
            (R_SC_CORNER, B_SC_CORNER, 0x200),
        ] {
            both(io, reg, mask, value)?;
        }
        for value in [0, 1] {
            field32(io, at(phy, R_UDP_COEEF), B_UDP_COEEF, value)?;
        }
    }
    Ok(())
}

/// `rtw89_phy_config_rf_reg_v1` over one path's radio table. Returns the
/// words `rtw89_phy_config_rf_reg_fw` then sends the firmware, 500 a page.
pub fn init_radio<I: AxIo + ?Sized>(
    io: &mut I,
    path: Phy,
    table: &Reg2<'_>,
    rfe: u8,
    cut: u8,
) -> Result<Vec<u32>, AxError> {
    let name = match path {
        Phy::Zero => RADIO_A,
        Phy::One => RADIO_B,
    };
    let mut words = Vec::new();
    phy_table::apply(table, name, rfe, cut, &mut |addr, data| {
        if addr == 0xFE {
            io.delay_us(50_000);
            return Ok(());
        }
        write_rf(io, path, addr, RFREG_MASK, data)?;
        // Linux warns of words past the last page and drops them.
        if addr >= 0x100 && words.len() < RF_WORDS {
            words.push(addr << 20 | data);
        }
        Ok(())
    })?;
    Ok(words)
}

/// `rtw89_phy_init_rf_nctl`, with `rtw89_phy_preinit_rf_nctl_be`, which unlike
/// the AX chips' waits for no answer.
pub fn init_calibration_engine<I: AxIo + ?Sized>(
    io: &mut I,
    table: &Reg2<'_>,
    rfe: u8,
    cut: u8,
) -> Result<(), AxError> {
    for (reg, mask, value) in [
        (R_GOTX_IQKDPK_C0, B_GOTX_IQKDPK, 3),
        (R_GOTX_IQKDPK_C1, B_GOTX_IQKDPK, 3),
        (R_IQKDPK_HC, B_IQKDPK_HC, 1),
        (R_CLK_GCK, B_CLK_GCK, 0x0F_FFFF),
        (R_IOQ_IQK_DPK, B_IOQ_IQK_DPK_CLKEN, 3),
        (R_IQK_DPK_RST, B_IQK_DPK_RST, 1),
        (R_IQK_DPK_PRST, B_IQK_DPK_PRST, 1),
        (R_IQK_DPK_PRST_C1, B_IQK_DPK_PRST, 1),
        (R_TXRFC, B_TXRFC_RST, 1),
        (R_IQK_DPK_RST_C1, B_IQK_DPK_RST, 1),
        (R_TXRFC_C1, B_TXRFC_RST, 1),
    ] {
        bb(io, reg, mask, value)?;
    }
    phy_table::apply(table, RF_NCTL, rfe, cut, &mut |addr, data| {
        table_entry(io, Phy::Zero, addr, data)
    })?;
    Ok(())
}

/// `rtw89_phy_bb_wrap_init_be`: no per-station or per-rate TX power yet.
pub fn init_power_block<I: AxIo + ?Sized>(io: &mut I) -> Result<(), AxError> {
    for band in 0..2 {
        let of = |reg: u32| reg + band * RTW89_MAC_BE_BAND_REG_OFFSET;
        for base in [R_BE_PWR_MACID_PATH_BASE, R_BE_PWR_MACID_LMT_BASE] {
            for id in 0..MAC_IDS {
                io.write32(base + 4 * id, 0)?;
            }
        }
        field32(io, of(R_BE_PWR_FTM_SS), B_BE_PWR_BY_RATE_DBW_ON, 3)?;
        for (first, last) in [
            (R_BE_PWR_BY_RATE, R_BE_PWR_BY_RATE_END),
            (R_BE_PWR_RULMT_START, R_BE_PWR_RULMT_END),
            (R_BE_PWR_RATE_OFST_CTRL, R_BE_PWR_RATE_OFST_END),
        ] {
            for reg in (first..=last).step_by(4) {
                io.write32(of(reg), 0)?;
            }
        }
        for (reg, mask) in [
            (R_BE_PWR_REF_CTRL, B_BE_PWR_OFST_LMT_DB),
            (R_BE_PWR_OFST_LMTBF, B_BE_PWR_OFST_LMTBF_DB),
            (R_BE_PWR_RATE_CTRL, B_BE_PWR_OFST_BYRATE_DB),
            (R_BE_PWR_OFST_RULMT, B_BE_PWR_OFST_RULMT_DB),
            (R_BE_PWR_OFST_SW, B_BE_PWR_OFST_SW_DB),
            (R_BE_PWR_FORCE_LMT, B_BE_PWR_FORCE_LMT_ON),
            (R_BE_PWR_RATE_CTRL, B_BE_FORCE_PWR_BY_RATE_EN),
            (R_BE_PWR_OFST_RULMT, B_BE_PWR_FORCE_RU_ENON),
            (R_BE_PWR_OFST_RULMT, B_BE_PWR_FORCE_RU_ON),
            (R_BE_PWR_FORCE_MACID, B_BE_PWR_FORCE_MACID_ALL),
            (R_BE_PWR_COEX_CTRL, B_BE_PWR_FORCE_COEX_ON),
            (R_BE_PWR_BOOST, B_BE_PWR_FORCE_RATE_ON),
        ] {
            field32(io, of(reg), mask, 0)?;
        }
        io.write32(of(R_BE_PWR_FTM), 0xE4_E431)?;
        field32(io, of(R_BE_PWR_FTM_SS), 0x7, 0)?;
        field32(
            io,
            R_BE_PWR_LISTEN_PATH + RTW89_MAC_BE_BAND_REG_OFFSET,
            B_BE_PWR_LISTEN_PATH_EN,
            2,
        )?;
        for band in 0..2 {
            let offset = band * RTW89_MAC_BE_BAND_REG_OFFSET;
            io.write32(R_BE_PWR_RSSI_TARGET_LMT + offset, 0x0201_FE00)?;
            io.write32(R_BE_PWR_TH + offset, 0x00FF_EC7E)?;
        }
    }
    Ok(())
}

/// `rtw8922a_set_syn01`: which paths' synthesizers run, path A first.
pub fn synthesizers<I: AxIo + ?Sized>(
    io: &mut I,
    cut: u8,
    running: [bool; 2],
) -> Result<(), AxError> {
    for (path, on) in PHYS.into_iter().zip(running) {
        let (mask, values): (u32, &[u32]) = match (cut, on) {
            (CHIP_CAV, true) => (RR_POW_SYN, &[3, 2, 3]),
            (CHIP_CAV, false) => (RR_POW_SYN, &[0]),
            (_, true) => (RR_POW_SYN_V1, &[0xF]),
            (_, false) => (RR_POW_SYN_V1, &[0]),
        };
        for &value in values {
            write_rf(io, path, RR_POW, mask, value)?;
        }
    }
    Ok(())
}

/// `rtw8922a_rfk_pll_init`.
pub fn init_pll<I: AxIo + ?Sized>(io: &mut I) -> Result<(), AxError> {
    for (reg, clear, set) in [
        (XTAL_SI_PLL_1, 0, 0xF8),
        (XTAL_SI_APBT, 0x60, 0),
        (XTAL_SI_XTAL_PLL, 0, 0x38),
    ] {
        let value = u32::from(xtal_si_read(io, reg)?);
        xtal_si_write(io, reg, value & !clear | set, 0xFF)?;
    }
    Ok(())
}

/// `rtw8922a_power_trim`: nothing on a chip whose bias trims are not
/// programmed.
pub fn power_trim<I: AxIo + ?Sized>(io: &mut I, trims: &Trims) -> Result<(), AxError> {
    let Some((amplifier, pad)) = trims.bias else {
        return Ok(());
    };
    for (cells, low, high) in [
        (amplifier, RR_BIASA_TXG_V1, RR_BIASA_TXA_V1),
        (pad, RR_BIASD_TXG_V1, RR_BIASD_TXA_V1),
    ] {
        for path in PHYS {
            let cell = u32::from(cells[path as usize]);
            write_rf(io, path, RR_BIASA, low, cell & 0xF)?;
            write_rf(io, path, RR_BIASA, high, cell >> 4)?;
        }
    }
    Ok(())
}
