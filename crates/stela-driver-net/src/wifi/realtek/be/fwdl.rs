// SPDX-License-Identifier: GPL-2.0 OR BSD-3-Clause
// Copyright(c) 2019-2023  Realtek Corporation
//! RTL8922AE firmware download: one attempt of `__rtw89_fw_download`
//! (`fw.c:1965`) with `include_bb` as the caller asks, through
//! `rtw89_mac_disable_cpu_be`, `set_cpu_en` and `wcpu_on`
//! (`mac_be.c:603-707`), `rtw89_fwdl_check_path_ready_be` and
//! `fwdl_get_status_be` (`:722-766`). The five attempts of
//! `rtw89_fw_download` and the failure dump are the caller's.
use super::firmware::{Image, Images, Section};
use super::power::bits;
use super::regs::*;
use crate::wifi::realtek::ax::io::{
    AxError, AxIo, Polled, clear32, field16, poll_sample_atomic, set32,
};
use alloc::vec::Vec;

/// `sizeof(struct rtw89_rxdesc_short_v2)`: the 8922A's `h2c_desc_size`, of
/// which only the first dword is filled.
pub const DESCRIPTOR_BYTES: usize = 24;
/// `RTW89_CORE_RX_TYPE_H2C` and `_FWDL` of a BE chip
/// (`rtw89_build_txwd_fwcmd0_v2`).
pub const RX_TYPE_H2C: u32 = 13;
const RX_TYPE_FWDL: u32 = 14;
/// `rtw89_h2c_pkt_set_hdr_fwdl`: H2C_CAT_MAC, H2C_CL_MAC_FWDL,
/// H2C_FUNC_MAC_FWHDR_DL, sequence 0.
const HEADER_COMMAND: u32 = 1 | 3 << 2;
/// The IDMEM the main image's security check is given (`fw.c`, 8922A only).
const SECURE_BOOT_MALLOC: u32 = 0x2024_8000;
const PATH_WAIT_US: u64 = 1_000_000;
/// `FWDL_WAIT_CNT`.
const READY_WAIT_US: u64 = 400_000;

/// Where the download's packets go: the firmware command queue.
pub trait Packets<I: AxIo + ?Sized> {
    /// Send one packet, its descriptor included, and wait until it is taken.
    fn submit(&mut self, io: &mut I, packet: &[u8]) -> Result<(), AxError>;
}

/// `rtw89_core_fill_txdesc_fwcmd_v2`.
pub fn descriptor(len: usize, rx_type: u32) -> [u8; DESCRIPTOR_BYTES] {
    let word = bits(BE_RXD_RPKT_LEN_MASK, len as u32) | bits(BE_RXD_RPKT_TYPE_MASK, rx_type);
    let mut descriptor = [0; DESCRIPTOR_BYTES];
    descriptor[..4].copy_from_slice(&word.to_le_bytes());
    descriptor
}

/// `__rtw89_fw_download_hdr`'s packet.
pub fn header_packet(image: &Image<'_>) -> Vec<u8> {
    let len = image.header.len() + 8;
    let mut packet = descriptor(len, RX_TYPE_H2C).to_vec();
    packet.extend_from_slice(&HEADER_COMMAND.to_le_bytes());
    packet.extend_from_slice(&(len as u32 & 0x3FFF).to_le_bytes());
    packet.extend_from_slice(&image.header);
    packet
}

/// `__rtw89_fw_download_main`'s packets for one section.
pub fn section_packets<'a>(
    section: Section<'a>,
    part_bytes: usize,
) -> impl Iterator<Item = Vec<u8>> + use<'a> {
    section.bytes.chunks(part_bytes).map(move |chunk| {
        let mut packet = descriptor(chunk.len(), RX_TYPE_FWDL).to_vec();
        packet.extend_from_slice(chunk);
        if let Some(key) = section.key {
            let at = packet.len() - key.len();
            packet[at..].copy_from_slice(key);
        }
        packet
    })
}

/// `rtw89_mac_disable_cpu_be`.
fn disable_cpu<I: AxIo + ?Sized>(io: &mut I) -> Result<(), AxError> {
    clear32(io, R_BE_PLATFORM_ENABLE, B_BE_WCPU_EN)?;
    set32(io, R_BE_PLATFORM_ENABLE, B_BE_HOLD_AFTER_RESET)?;
    set32(io, R_BE_PLATFORM_ENABLE, B_BE_WCPU_EN)?;
    let kept = io.read32(R_BE_WCPU_FW_CTRL)? & B_BE_RUN_ENV_MASK;
    io.write32(R_BE_WCPU_FW_CTRL, kept)?;
    set32(io, R_BE_DCPU_PLATFORM_ENABLE, B_BE_DCPU_PLATFORM_EN)?;
    for reg in [R_BE_UDM0, R_BE_HALT_C2H, R_BE_UDM2] {
        io.write32(reg, 0)?;
    }
    Ok(())
}

/// `rtw89_mac_fwdl_enable_wcpu_be(0, dlfw = true, include_bb)`.
fn enable_cpu<I: AxIo + ?Sized>(io: &mut I, include_bb: bool) -> Result<(), AxError> {
    let baseband = if include_bb { B_BE_BBMCU0_FWDL_EN } else { 0 };
    set32(io, R_BE_WCPU_FW_CTRL, B_BE_WLANCPU_FWDL_EN | baseband)?;
    for reg in [
        R_BE_UDM1,
        R_BE_UDM2,
        R_BE_BOOT_DBG,
        R_BE_HALT_H2C,
        R_BE_HALT_C2H,
        R_BE_HALT_H2C_CTRL,
        R_BE_HALT_C2H_CTRL,
    ] {
        io.write32(reg, 0)?;
    }
    io.write32(R_BE_HISR0, B_BE_HALT_C2H_INT)?;
    set32(io, R_BE_SYS_CLK_CTRL, B_BE_CPU_CLK_EN)?;
    clear32(
        io,
        R_BE_SYS_CFG5,
        B_BE_WDT_WAKE_PCIE_EN | B_BE_WDT_WAKE_USB_EN,
    )?;
    clear32(
        io,
        R_BE_WCPU_FW_CTRL,
        B_BE_WDT_PLT_RST_EN | B_BE_WCPU_ROM_CUT_GET,
    )?;
    io.write32(R_BE_SECURE_BOOT_MALLOC_INFO, 0)?;
    clear32(io, R_BE_GPIO_MUXCFG, B_BE_BOOT_MODE)?;
    field16(io, R_BE_BOOT_REASON, B_BE_BOOT_REASON_MASK as u16, 0)?;
    clear32(io, R_BE_PLATFORM_ENABLE, B_BE_WCPU_EN)?;
    clear32(io, R_BE_PLATFORM_ENABLE, B_BE_HOLD_AFTER_RESET)?;
    set32(io, R_BE_PLATFORM_ENABLE, B_BE_WCPU_EN)
}

/// A device that is gone reads all ones, which would pass every check here.
fn control<I: AxIo + ?Sized>(io: &mut I) -> Result<u32, AxError> {
    match io.read32(R_BE_WCPU_FW_CTRL)? {
        u32::MAX => Err(AxError::AllOnes {
            register: R_BE_WCPU_FW_CTRL,
        }),
        value => Ok(value),
    }
}

fn wait<I: AxIo + ?Sized>(
    io: &mut I,
    timeout: u64,
    done: impl Fn(u32) -> bool,
    what: impl Fn(u32) -> &'static str,
) -> Result<(), AxError> {
    match poll_sample_atomic(io, 1, timeout, false, control, |value| done(value))? {
        Polled::Met(_) => Ok(()),
        Polled::Expired(value) => Err(AxError::FirmwareStatus {
            what: what(value),
            fw_ctrl: value,
        }),
    }
}

/// `B_BE_WCPU_FWDL_STATUS_MASK` as the firmware reports it.
fn status(control: u32) -> u32 {
    (control & B_BE_WCPU_FWDL_STATUS_MASK) >> B_BE_WCPU_FWDL_STATUS_MASK.trailing_zeros()
}

/// `fwdl_status_map`.
fn status_name(control: u32) -> &'static str {
    match status(control) {
        4 => "checksum failed",
        5 | 6 => "security check failed",
        7 => "cut mismatch",
        _ => "not ready",
    }
}

/// `rtw89_fw_check_rdy(RTW89_FWDL_CHECK_FREERTOS_DONE)`: raw status 3 is
/// `RTW89_FWDL_WCPU_FW_INIT_RDY`.
pub fn check_ready<I: AxIo + ?Sized>(io: &mut I) -> Result<(), AxError> {
    wait(io, READY_WAIT_US, |value| status(value) == 3, status_name)
}

/// `rtw89_fw_download_suit`: `done` is the enable bit the chip clears once it
/// has taken the image.
fn suit<I: AxIo + ?Sized>(
    io: &mut I,
    queue: &mut dyn Packets<I>,
    image: &Image<'_>,
    malloc: bool,
    done: u32,
) -> Result<(), AxError> {
    if malloc {
        io.write32(R_BE_SECURE_BOOT_MALLOC_INFO, SECURE_BOOT_MALLOC)?;
    }
    wait(
        io,
        PATH_WAIT_US,
        |value| value & B_BE_H2C_PATH_RDY != 0,
        |_| "H2C path not ready",
    )?;
    queue.submit(io, &header_packet(image))?;
    wait(
        io,
        PATH_WAIT_US,
        |value| value & B_BE_DLFW_PATH_RDY != 0,
        |_| "FWDL path not ready",
    )?;
    io.write32(R_BE_HALT_H2C_CTRL, 0)?;
    io.write32(R_BE_HALT_C2H_CTRL, 0)?;
    for &section in &image.sections {
        for packet in section_packets(section, image.part_bytes) {
            queue.submit(io, &packet)?;
        }
    }
    wait(
        io,
        READY_WAIT_US,
        |value| value & done == 0 || status(value) == 3,
        status_name,
    )
}

/// One attempt: the main image, then the baseband MCU's when `include_bb`.
/// A failure leaves the processor as it stands; the next attempt stops it
/// first, as Linux's does.
pub fn download<I: AxIo + ?Sized>(
    io: &mut I,
    queue: &mut dyn Packets<I>,
    images: &Images<'_>,
    include_bb: bool,
) -> Result<(), AxError> {
    // rtw89_mac_fwdl_preconfig_be; doing it before every try changes nothing.
    clear32(
        io,
        R_BE_FW_AUTO_CAL_DELAY,
        B_BE_WCPU_FW_DELAY_COUNT_VALID | B_BE_WCPU_FW_DELAY_COUNT_MASK,
    )?;
    disable_cpu(io)?;
    enable_cpu(io, include_bb)?;
    suit(io, queue, &images.main, true, B_BE_WLANCPU_FWDL_EN)?;
    if include_bb {
        suit(io, queue, &images.baseband, false, B_BE_BBMCU0_FWDL_EN)?;
    }
    io.delay_us(5_000);
    check_ready(io)
}
