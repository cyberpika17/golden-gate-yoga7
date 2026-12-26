// SPDX-License-Identifier: GPL-2.0-only
// Native adaptation of sdhci-pci-o2micro.c, Copyright 2013 BayHub Technology Ltd.
// Authors: Peter Guo, Adam Lee, Ernest Zhang.
//! SEABIRD1 (1217:8621): the SEABIRD case of `sdhci_pci_o2_probe` and the
//! clock and power steps of `sdhci_pci_o2_set_clock` and
//! `sdhci_pci_o2_set_power`. Capabilities are only right after
//! [`prepare`]: its PLL setting raises the base clock they state.
//!
//! Linux reads none of these registers back, and which of their bits hold
//! what was written is not documented, so only the write protection is
//! checked here.
use super::{DLL_SELECT, LOCK_WP, OUTPUT_CLOCK, PHASE, PLL_SETTING};
use crate::{block::BlockError, bus::pci::ConfigSpace};

const TUNING: u16 = 0x300;
const MISC_CTRL2: u16 = 0xf0;
const DETECT: u16 = 0x324;
const FUNC_REG4: u16 = 0x3e4;
const FREG4_ENABLE_CLK_SET: u32 = 1 << 22;
const PLL_200M: u32 = 0x2510_0000;
const LOCKED: u8 = 0x80;

fn unlocked(
    r: &mut dyn ConfigSpace,
    operation: impl FnOnce(&mut dyn ConfigSpace) -> Result<(), BlockError>,
) -> Result<(), BlockError> {
    let lock = r.read8(LOCK_WP)?;
    r.write8(LOCK_WP, lock & !LOCKED)?;
    if r.read8(LOCK_WP)? & LOCKED != 0 {
        return Err(BlockError::Unsupported(
            "O2Micro SEABIRD1 configuration did not unlock",
        ));
    }
    let result = operation(r);
    // A failed access leaves the function to its owner, as the older parts do.
    if matches!(&result, Err(BlockError::Config(_))) {
        return result;
    }
    // Close the write-protection window whatever else the operation did.
    let close = (|| {
        let lock = r.read8(LOCK_WP)?;
        r.write8(LOCK_WP, lock | LOCKED)?;
        if r.read8(LOCK_WP)? & LOCKED == 0 {
            return Err(BlockError::Unsupported(
                "O2Micro SEABIRD1 configuration did not lock again",
            ));
        }
        Ok(())
    })();
    result.and(close)
}

pub(in crate::sdhci) fn prepare(r: &mut dyn ConfigSpace) -> Result<(), BlockError> {
    unlocked(r, |r| {
        let pll = r.read32(PLL_SETTING)?;
        if pll & 0xff00_0000 == 0x0100_0000 {
            r.write32(PLL_SETTING, pll & 0xffff | 0x1f34_0000)?;
        } else {
            r.write32(PLL_SETTING, pll & 0xffff | PLL_200M)?;
            let function = r.read32(FUNC_REG4)?;
            r.write32(FUNC_REG4, function | FREG4_ENABLE_CLK_SET)?;
        }
        r.write8(TUNING, 0x55)?;
        let misc = r.read32(MISC_CTRL2)?;
        r.write32(MISC_CTRL2, misc & 0xffe7_ffff | 0x0018_0000)?;
        r.write32(DETECT, 1)?;
        Ok(())
    })
}

/// The 200 MHz base clock and its plain output, for every timing below
/// SDR104, which this driver does not run here.
pub(in crate::sdhci) fn before_clock(r: &mut dyn ConfigSpace) -> Result<(), BlockError> {
    unlocked(r, |r| {
        let pll = r.read32(PLL_SETTING)?;
        if pll & 0xffff_0000 != PLL_200M {
            r.write32(PLL_SETTING, pll & 0xffff | PLL_200M)?;
        }
        let output = r.read32(OUTPUT_CLOCK)?;
        r.write32(OUTPUT_CLOCK, output & !(DLL_SELECT | PHASE))?;
        Ok(())
    })
}

pub(in crate::sdhci) fn power_off(r: &mut dyn ConfigSpace) -> Result<(), BlockError> {
    unlocked(r, |r| {
        let output = r.read32(OUTPUT_CLOCK)?;
        r.write32(OUTPUT_CLOCK, output & !DLL_SELECT)?;
        Ok(())
    })
}
