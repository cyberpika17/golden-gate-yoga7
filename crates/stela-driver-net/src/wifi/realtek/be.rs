// SPDX-License-Identifier: GPL-2.0 OR BSD-3-Clause
// Copyright(c) 2023  Realtek Corporation
//! RTL8922AE (rtw89, the "BE" generation, PCI 10ec:8922), ported layer by
//! layer beside the AX chips of [`super::ax`], whose register window and
//! polling helpers it uses. Its registers, efuse format, descriptors and
//! command tables differ from theirs, so its steps are its own; its radio
//! calibration runs in the chip's firmware, which the driver only asks for.
//!
//! A `--wifi` boot starts it as a station through [`live`], under the steps
//! every rtw89 chip shares ([`super::ax::live`]). Experimental: it has run
//! only against a modelled chip, never on an RTL8922AE. It uses 20 MHz
//! channels at 2.4 and 5 GHz, and keeps the antennas from Bluetooth.
use super::ax;

pub mod bb;
pub mod bringup;
pub mod channel;
pub mod coex;
pub mod dm;
pub mod efuse;
pub mod firmware;
pub mod fwdl;
pub mod h2c;
pub mod live;
pub mod mac;
pub mod pci;
pub mod phy;
pub mod power;
pub mod ppdu;
pub mod regs;
pub mod rfk;
pub mod rx;
pub mod station;
#[cfg(test)]
mod tests;
pub mod txpwr;

/// `CHIP_CAV` (`core.h`): the A cut, which some steps leave alone.
pub const CHIP_CAV: u8 = 0;
/// `CHIP_CBV`.
pub const CHIP_CBV: u8 = 1;

/// Stop a chip that firmware or an earlier driver left running, before its
/// requester is taken over, as [`super::ax::bringup::quiesce`] does an AX
/// chip: its DMA stopped, then the MAC powered off. Returns whether the MAC
/// was on. A chip in power save is refused, as nothing proves its DMA idle.
pub fn quiesce<I: ax::AxIo + ?Sized>(io: &mut I) -> Result<bool, ax::AxError> {
    use regs::*;
    let state = io.read32(R_BE_IC_PWR_STATE)?;
    match (state & B_BE_WLMAC_PWR_STE_MASK) >> B_BE_WLMAC_PWR_STE_MASK.trailing_zeros() {
        MAC_AX_MAC_OFF => Ok(false),
        MAC_AX_MAC_ON => {
            pci::stop_dma(io)?;
            power::power_off(io)?;
            Ok(true)
        }
        state => Err(ax::AxError::MacPowerState(state as u8)),
    }
}
