//! Call audio (`--bluetooth-calls`): which synchronous connections (SCO,
//! eSCO) of the host's controller the guest may have, and the one it has.
//!
//! Off unless the owner offers it ([`Calls::offer`]), and then the bridge
//! refuses every voice link as it always has. Offered, the guest may set up
//! or accept one voice link at a time, whose data are 16-bit linear samples
//! at 8 kHz, which the controller codes as CVSD: 16 bytes a millisecond each
//! way. A wideband (mSBC) link is refused: Apple's module codes mSBC in the
//! controller, and the lent one is not known to, so its data would not be
//! what the guest expects.
//!
//! This decides and follows; the audio itself crosses in `super::super::sco`.
use super::{
    ACL_LINK, CONNECTION_COMPLETE, DISCONNECTION_COMPLETE, SYNCHRONOUS_CONNECTION_COMPLETE,
    address_at, handle, policy,
};
use crate::usb::hci::sco::PACKET_DATA;
use alloc::vec::Vec;

/// Unsupported Feature or Parameter Value (Vol 1 Part F 1.3).
pub const UNSUPPORTED: u8 = 0x11;
/// Remote User Terminated Connection, a reason Disconnect allows (7.1.6).
const TERMINATED: u8 = 0x13;
/// CVSD, in Synchronous Connection Complete's Air_Mode (7.7.35).
const CVSD: u8 = 0x02;
/// The Voice_Setting bits that matter here (Vol 4 Part E 6.12) and their
/// values for signed 16-bit linear samples coded as CVSD on the air. The
/// others are the linear PCM bit position, unused over USB.
const VOICE_MASK: u16 = 0x03e3;
const CVSD_16_BIT: u16 = 0x0060;
/// The bandwidths that are 64 kbit/s: 8000 bytes a second, and "don't care".
const BANDWIDTHS: [u32; 2] = [8000, u32::MAX];

/// The voice link the guest has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Link {
    pub handle: u16,
    /// Another number for each link of the boot, so that a link that closed
    /// and one that opened with its handle are told apart.
    pub generation: u32,
}

/// What a connection event says of voice links.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    None,
    Opened(u16),
    Closed(u16),
    /// The controller opened one that cannot be carried: disconnect it.
    Unwanted(u16),
}

#[derive(Debug, Clone, Default)]
pub struct Calls {
    /// Whether the guest is shown and given voice links.
    offered: bool,
    /// Whether the owner said it can no longer carry them.
    failed: bool,
    /// The controller's synchronous packet length and count, once read.
    buffers: Option<(u8, u16)>,
    /// The default voice setting the guest wrote since the last reset.
    setting: Option<u16>,
    /// Set up, accepted, but not yet complete.
    connecting: bool,
    link: Option<Link>,
    /// The ACL connection under the link, which ends with it.
    over: Option<u16>,
    /// The peers of the classic connections open, by handle.
    peers: Vec<(u16, [u8; 6])>,
    generation: u32,
}

fn sixteen(p: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(p.get(at..at + 2)?.try_into().ok()?))
}

fn bandwidth(p: &[u8], at: usize) -> bool {
    p.get(at..at + 4)
        .and_then(|b| b.try_into().ok())
        .is_some_and(|b| BANDWIDTHS.contains(&u32::from_le_bytes(b)))
}

impl Calls {
    pub fn offer(&mut self) {
        self.offered = true;
    }

    pub fn offered(&self) -> bool {
        self.offered
    }

    /// Whether the guest is shown voice: not once it is known that no link
    /// can be carried.
    pub fn shown(&self) -> bool {
        self.offered && !self.failed && self.buffers.is_none_or(Self::usable)
    }

    fn usable((length, count): (u8, u16)) -> bool {
        usize::from(length) >= PACKET_DATA && count > 0
    }

    /// The owner can no longer carry voice: no link from now on.
    pub fn fail(&mut self) {
        self.failed = true;
    }

    pub fn link(&self) -> Option<Link> {
        self.link
    }

    /// Whether a peer's request for a voice link goes to the guest.
    pub fn takes(&self) -> bool {
        self.ready() && self.link.is_none() && !self.connecting
    }

    fn ready(&self) -> bool {
        self.offered && !self.failed && self.buffers.is_some_and(Self::usable)
    }

    /// Read Buffer Size's returns from the controller.
    pub fn buffers(&mut self, returns: &[u8]) {
        if let &[_, _, length, _, _, low, high] = returns {
            self.buffers = Some((length, u16::from_le_bytes([low, high])));
        }
    }

    /// The controller answered the guest's Write Voice Setting.
    pub fn wrote_setting(&mut self, parameters: &[u8]) {
        self.setting = sixteen(parameters, 0);
    }

    /// The status `packet`, a command of [`policy::VOICE`], is refused with
    /// here, if it is: only a link that can be carried goes to the
    /// controller.
    pub fn refuses(&self, packet: &[u8]) -> Option<u8> {
        let p = packet.get(3..)?;
        let (at, setting) = match super::opcode(packet) {
            policy::SETUP_VOICE => (2, 12),
            policy::ACCEPT_VOICE => (6, 16),
            _ => return None,
        };
        if !self.takes() {
            return Some(policy::LIMITED_RESOURCES);
        }
        let carried = bandwidth(p, at)
            && bandwidth(p, at + 4)
            && sixteen(p, setting).is_some_and(|s| s & VOICE_MASK == CVSD_16_BIT);
        (!carried).then_some(UNSUPPORTED)
    }

    /// The controller took `opcode`, one of [`policy::VOICE`].
    pub fn took(&mut self, opcode: u16, parameters: &[u8]) {
        match opcode {
            policy::SETUP_VOICE => {
                self.connecting = true;
                self.over = sixteen(parameters, 0).map(|h| h & 0x0fff);
            }
            policy::ACCEPT_VOICE => {
                self.connecting = true;
                self.over = None;
            }
            _ => {}
        }
    }

    /// Follows a connection event of the controller.
    pub fn event(&mut self, event: &[u8]) -> Change {
        if !self.offered {
            return Change::None;
        }
        let (status, open, carried) = match *event {
            [
                SYNCHRONOUS_CONNECTION_COMPLETE,
                17,
                status,
                low,
                high,
                ..,
                air_mode,
            ] => (status, handle(low, high), air_mode == CVSD),
            // A SCO link accepted with Accept Connection Request: its coding
            // is the default voice setting's.
            [CONNECTION_COMPLETE, 11, status, low, high, .., 0, _] => (
                status,
                handle(low, high),
                self.setting.is_some_and(|s| s & VOICE_MASK == CVSD_16_BIT),
            ),
            [CONNECTION_COMPLETE, 11, 0, low, high, .., ACL_LINK, _] => {
                let open = handle(low, high);
                self.peers.retain(|(known, _)| *known != open);
                self.peers
                    .extend(address_at(event, 5).map(|peer| (open, peer)));
                return Change::None;
            }
            [DISCONNECTION_COMPLETE, 4, 0, low, high, _] => {
                return self.closed(handle(low, high));
            }
            _ => return Change::None,
        };
        self.connecting = false;
        if status != 0 {
            return Change::None;
        }
        if !carried || self.link.is_some() || !self.ready() {
            return Change::Unwanted(open);
        }
        let peer = address_at(event, 5);
        self.over = self
            .peers
            .iter()
            .find(|(_, known)| Some(*known) == peer)
            .map(|(under, _)| *under)
            .or(self.over);
        self.generation = self.generation.wrapping_add(1);
        self.link = Some(Link {
            handle: open,
            generation: self.generation,
        });
        Change::Opened(open)
    }

    fn closed(&mut self, closed: u16) -> Change {
        self.peers.retain(|(known, _)| *known != closed);
        // A connection's end ends its voice link; the controller says so
        // first (7.1.6), but audio must not outlive it should it not.
        if self.over == Some(closed) {
            self.connecting = false;
            self.over = None;
        } else if self.link.is_none_or(|link| link.handle != closed) {
            return Change::None;
        }
        match self.link.take() {
            Some(link) => Change::Closed(link.handle),
            None => Change::None,
        }
    }

    /// Every link is gone: a reset, a new configuration or the fallback.
    /// The link that was open.
    pub fn clear(&mut self) -> Option<Link> {
        self.connecting = false;
        self.over = None;
        self.setting = None;
        self.peers.clear();
        self.link.take()
    }

    /// The Disconnect command that ends the voice link `open`.
    pub fn disconnect(open: u16) -> policy::ChipCommand {
        policy::disconnect_voice(open, TERMINATED)
    }
}

/// The peer an Accept Synchronous Connection Request names.
pub fn accepts(packet: &[u8]) -> Option<[u8; 6]> {
    (super::opcode(packet) == policy::ACCEPT_VOICE)
        .then(|| address_at(packet, 3))
        .flatten()
}
