// SPDX-License-Identifier: GPL-2.0 OR BSD-3-Clause
// Copyright(c) 2019-2023  Realtek Corporation
//! The images an RTL8922AE takes from its one firmware file
//! (`rtw89/rtw8922a_fw-4.bin`): the main image from the container by chip cut
//! (`rtw89_mfw_recognize`) and the baseband MCU's from the elements after it
//! (`__rtw89_fw_recognize_from_elm`), each with a version 1 header
//! (`rtw89_fw_hdr_parser_v1`), whose security section carries a pool of
//! signatures of which a secure-boot chip is given its own
//! (`__parse_formatted_mssc`, `__get_mssc_key_idx`).
use super::efuse::Secure;
use crate::wifi::realtek::ax::elements::{self, ElementError};
use alloc::vec::Vec;

/// `RTW89_FW_NORMAL`.
const TYPE_NORMAL: u8 = 1;
const MFW_SIGNATURE: u8 = 0xFF;
const MFW_HEADER: usize = 16;
const MFW_ENTRY: usize = 16;
/// `RTW89_FW_ELEMENT_ID_BBMCU0`.
const ID_BBMCU0: u32 = 0;

/// `struct rtw89_fw_hdr_v1` and its section's.
const HEADER: usize = 48;
const SECTION: usize = 16;
/// `FWDL_SECTION_MAX_NUM`.
const MAX_SECTIONS: usize = 10;
/// `FWDL_SECTION_CHKSUM_LEN` and `FWDL_SECURITY_CHKSUM_LEN`.
const CHECKSUM: usize = 8;
const SECURITY_SECTION: u32 = 9;
/// `FWDL_SECURITY_SIGLEN`.
const SIGNATURE: usize = 512;
const FORMATTED_MSSC: u32 = 0xFF;
/// `struct rtw89_fw_mss_pool_hdr`.
const POOL_HEADER: usize = 32;
const POOL_MAGIC: &[u8] = b"MSSKPOOL";
/// `FWDL_MSS_POOL_DEFKEYSETS_SIZE`.
const DEFAULT_KEYSETS: usize = 8;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    /// A field or section runs past its image.
    Length,
    /// Not the container, or no image in it for this cut.
    NoImage,
    /// No baseband MCU image for this cut.
    NoBasebandImage,
    HeaderVersion(u8),
    Header(&'static str),
    Element(ElementError),
}

/// One section of an image as the download sends it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Section<'a> {
    pub kind: u8,
    /// Its checksum included.
    pub bytes: &'a [u8],
    /// The signature that takes the place of the section's last bytes on a
    /// secure-boot chip.
    pub key: Option<&'a [u8]>,
}

/// A version 1 image, ready to send.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Image<'a> {
    /// The header packet's image header: no dynamic part, and only the
    /// descriptors of [`Self::sections`].
    pub header: Vec<u8>,
    pub sections: Vec<Section<'a>>,
    /// Bytes of a section one packet carries.
    pub part_bytes: usize,
    /// Major, minor, sub and index.
    pub version: [u8; 4],
}

fn bytes(data: &[u8], at: usize, len: usize) -> Result<&[u8], Error> {
    at.checked_add(len)
        .and_then(|end| data.get(at..end))
        .ok_or(Error::Length)
}

fn le32(data: &[u8], at: usize) -> Result<u32, Error> {
    let b = bytes(data, at, 4)?;
    Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn le16(data: &[u8], at: usize) -> Result<usize, Error> {
    let b = bytes(data, at, 2)?;
    Ok(usize::from(u16::from_le_bytes([b[0], b[1]])))
}

/// What `__parse_formatted_mssc` finds after a security section.
struct Pool<'a> {
    len: usize,
    /// The section is sent: always for a chip without secure boot.
    usable: bool,
    key: Option<&'a [u8]>,
}

fn formatted_pool<'a>(
    content: &'a [u8],
    section: usize,
    dsp_checksum: bool,
    secure: Option<&Secure>,
) -> Result<Pool<'a>, Error> {
    let pool = content.get(section..).ok_or(Error::Length)?;
    let header = bytes(pool, 0, POOL_HEADER)?;
    if &header[..8] != POOL_MAGIC {
        return Err(Error::Header("wrong signature pool magic"));
    }
    let (default_keys, format) = (header[16] != 0, header[20]);
    let (devices, pairs) = (usize::from(header[21]), le16(header, 22)?);
    let (customers, keys) = (le16(header, 24)?, le16(header, 26)?);
    if format != 0 {
        return Err(Error::Header("unknown signature pool table format"));
    }
    let table = keys
        .checked_mul(customers)
        .and_then(|n| n.checked_mul(devices))
        .ok_or(Error::Length)?
        / 8
        + if default_keys { DEFAULT_KEYSETS } else { 0 };
    let raw = le32(header, 12)? as usize;
    if table + POOL_HEADER != raw {
        return Err(Error::Header("signature pool table size disagrees"));
    }
    // Two padding bits below the length, then 512 when none is given.
    let mut sign = le16(content, 60)? >> 2;
    if sign == 0 {
        sign = SIGNATURE;
    }
    if dsp_checksum {
        sign += CHECKSUM;
    }
    let len = pairs
        .checked_mul(sign)
        .and_then(|n| n.checked_add(raw))
        .ok_or(Error::Length)?;
    bytes(pool, 0, len)?;
    let Some(secure) = secure else {
        return Ok(Pool {
            len,
            usable: true,
            key: None,
        });
    };
    let select = le32(content, 58)?;
    let index = (select == 0 || select == secure.sb_sel_mgn)
        .then(|| {
            key_index(
                secure,
                &pool[POOL_HEADER..raw],
                default_keys,
                customers,
                keys,
            )
        })
        .flatten();
    let key = match index {
        Some(index) if index < pairs => Some(bytes(pool, raw + sign * index, sign)?),
        _ => None,
    };
    Ok(Pool {
        len,
        usable: key.is_some(),
        key,
    })
}

/// `__get_mssc_key_idx`: the chip's place in the pool's bitmap, then how many
/// keys the file holds before it.
fn key_index(
    secure: &Secure,
    table: &[u8],
    default_keys: bool,
    customers: usize,
    keys: usize,
) -> Option<usize> {
    let (customer, key) = (usize::from(secure.customer), usize::from(secure.key));
    // get_mss_dev_type_idx.
    let device = match secure.device_type {
        0xF => None,
        0xC => Some(0),
        0xA => Some(1),
        0x9 => Some(2),
        0x6 => Some(3),
        _ => return None,
    };
    let at = match device {
        None if !default_keys => return None,
        None => customer * keys + key,
        Some(device) => {
            let first = if default_keys { DEFAULT_KEYSETS * 8 } else { 0 };
            first + device * keys * customers + customer * keys + key
        }
    };
    let cell = *table.get(at / 8)?;
    let below = (1u8 << (at % 8)) - 1;
    (cell >> (at % 8) & 1 != 0).then(|| {
        let before: u32 = table[..at / 8].iter().map(|cell| cell.count_ones()).sum();
        (before + (cell & below).count_ones()) as usize
    })
}

impl<'a> Image<'a> {
    /// `rtw89_fw_hdr_parser_v1`, with the header
    /// `__rtw89_fw_download_tweak_hdr_v1` leaves.
    pub fn parse(data: &'a [u8], secure: Option<&Secure>) -> Result<Self, Error> {
        let version = (le32(data, 12)? >> 24) as u8;
        if version != 1 {
            return Err(Error::HeaderVersion(version));
        }
        let (w6, w7) = (le32(data, 24)?, le32(data, 28)?);
        let count = (w6 >> 8 & 0xFF) as usize;
        if count == 0 || count > MAX_SECTIONS {
            return Err(Error::Header("section count out of range"));
        }
        let dsp_checksum = w6 & 1 << 24 != 0;
        let part_bytes = (w7 & 0xFFFF) as usize;
        if part_bytes == 0 {
            return Err(Error::Header("no part size"));
        }
        let base = HEADER + count * SECTION;
        let mut at = base;
        if w7 & 1 << 16 != 0 {
            at = (le32(data, 20)? >> 16) as usize;
            if at < base || le32(data, base)? as usize != at - base {
                return Err(Error::Header("dynamic header length disagrees"));
            }
        }
        let mut header = bytes(data, 0, HEADER)?.to_vec();
        let mut sections = Vec::with_capacity(count);
        let mut secured = false;
        for index in 0..count {
            let descriptor = bytes(data, HEADER + index * SECTION, SECTION)?;
            let w1 = le32(descriptor, 4)?;
            let kind = w1 >> 24 & 0xF;
            let len = (w1 & 0xFF_FFFF) as usize + if w1 & 1 << 28 != 0 { CHECKSUM } else { 0 };
            let content = bytes(data, at, len)?;
            at += len;
            let mut key = None;
            if kind == SECURITY_SECTION {
                let signatures = le32(descriptor, 8)? & 0xFF;
                if signatures == FORMATTED_MSSC {
                    let pool = formatted_pool(&data[at - len..], len, dsp_checksum, secure)?;
                    at += pool.len;
                    // Only the first security section the chip can use is sent.
                    if secured || !pool.usable {
                        continue;
                    }
                    key = pool.key;
                } else {
                    // The older plain list, picked by an efuse index this
                    // chip's firmware files no longer use.
                    if secure.is_some() {
                        return Err(Error::Header("plain signature list on a secure chip"));
                    }
                    let each = SIGNATURE + if dsp_checksum { CHECKSUM } else { 0 };
                    at += signatures as usize * each;
                }
                secured = true;
            }
            // `__rtw89_fw_download_main` copies the key only into a section
            // that is one packet and has room for it.
            if key.is_some_and(|key| len > part_bytes || len < key.len()) {
                return Err(Error::Header("signature does not fit its section"));
            }
            header.extend_from_slice(descriptor);
            sections.push(Section {
                kind: kind as u8,
                bytes: content,
                key,
            });
        }
        if at != data.len() {
            return Err(Error::Length);
        }
        header[25] = sections.len() as u8;
        Ok(Self {
            header,
            sections,
            part_bytes,
            version: [data[4], data[5], data[6], data[7]],
        })
    }
}

/// The two images of one start.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Images<'a> {
    pub main: Image<'a>,
    pub baseband: Image<'a>,
}

/// The images `file` holds for chip cut `cut`.
/// Whether `file` holds readable images for cut `cut`, before anything is
/// done to the chip. Its signatures are chosen later, once the chip has said
/// whether it needs them.
pub fn check(file: &[u8], cut: u8) -> Result<(), crate::wifi::realtek::firmware::ParseError> {
    use crate::wifi::realtek::firmware::ParseError;
    images(file, cut, None)
        .map(|_| ())
        .map_err(|error| match error {
            Error::NoImage | Error::NoBasebandImage => ParseError::NoCompatibleFirmware { cut },
            Error::Length => ParseError::Length,
            Error::HeaderVersion(_) | Error::Header(_) => ParseError::DynamicHeader,
            Error::Element(_) => ParseError::Signature,
        })
}

pub fn images<'a>(file: &'a [u8], cut: u8, secure: Option<&Secure>) -> Result<Images<'a>, Error> {
    if file.first() != Some(&MFW_SIGNATURE) {
        return Err(Error::NoImage);
    }
    let count = usize::from(bytes(file, 1, 1)?[0]);
    let mut main: Option<(u8, &[u8])> = None;
    for index in 0..count {
        let entry = bytes(file, MFW_HEADER + index * MFW_ENTRY, MFW_ENTRY)?;
        let (entry_cut, kind, test) = (entry[0], entry[1], entry[2]);
        if kind == TYPE_NORMAL
            && test == 0
            && entry_cut <= cut
            && main.is_none_or(|(taken, _)| taken < entry_cut)
        {
            let (at, len) = (le32(entry, 4)? as usize, le32(entry, 8)? as usize);
            main = Some((entry_cut, bytes(file, at, len)?));
        }
    }
    let (_, main) = main.ok_or(Error::NoImage)?;
    // Baseband images are in decreasing order: the first that fits is taken.
    let mut baseband = None;
    elements::walk(file, &mut |element| {
        if element.id == ID_BBMCU0 && element.head[0] <= cut && baseband.is_none() {
            baseband = Some(element.contents);
        }
    })
    .map_err(Error::Element)?;
    Ok(Images {
        main: Image::parse(main, secure)?,
        baseband: Image::parse(baseband.ok_or(Error::NoBasebandImage)?, secure)?,
    })
}
