//! The Wi-Fi part of a checked install (`Mode::Check`): the frames that ask
//! a network for an address and the words for what came of it. A DHCP offer
//! comes back only over a link that carries encrypted data both ways, which
//! the join's own handshake does not show. Only a discover is sent, so no
//! address is taken.
use alloc::{format, string::String, vec::Vec};

/// How long a join may take, which leaves a failed one its retries, and the
/// most the whole check may, should the link come and go.
pub const JOIN_US: u64 = 90_000_000;
pub const LIMIT_US: u64 = 120_000_000;
/// How long after the join an offer may take, and between two discovers.
pub const OFFER_US: u64 = 15_000_000;
pub const RESEND_US: u64 = 3_000_000;
/// The wait between two polls of the adapter.
pub const POLL_US: u64 = 2_000;

/// What the check saw.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Seen {
    pub scans: u64,
    pub networks: usize,
    pub strongest_dbm: Option<i8>,
    /// No network is saved, so only a scan is asked for.
    pub scan_only: bool,
    pub joined: bool,
    pub wrong_password: bool,
    pub not_in_range: bool,
    pub offer: bool,
    pub broken: bool,
}

impl Seen {
    /// Whether Wi-Fi did all this check asks of it.
    pub fn passed(&self) -> bool {
        self.offer && !self.broken
    }

    /// The result in one plain line, with no network's name.
    pub fn line(&self) -> String {
        let heard = match (self.networks, self.strongest_dbm) {
            (0, _) => String::from("no networks heard"),
            (1, Some(dbm)) => format!("1 access point heard, {dbm} dBm"),
            (count, Some(dbm)) => format!("{count} access points heard, strongest {dbm} dBm"),
            (count, None) => format!("{count} access points heard"),
        };
        let result = if self.broken {
            "FAIL: the card stopped answering"
        } else if self.offer {
            "PASS: joined, and the network answered"
        } else if self.joined {
            "PARTLY: joined, but the network gave no address"
        } else if self.wrong_password {
            "FAIL: the password may be wrong, or the network's last join step got no answer"
        } else if self.networks == 0 {
            "FAIL: the card started but heard nothing"
        } else if self.scan_only {
            "PARTLY: it can scan. Save a network with W to test joining"
        } else if self.not_in_range {
            "FAIL: the saved network was not heard"
        } else {
            "FAIL: it did not join in time"
        };
        format!("Wi-Fi check {result} ({heard})")
    }
}

fn checksum(bytes: &[u8]) -> u16 {
    let mut sum: u32 = bytes
        .chunks(2)
        .map(|pair| u32::from(pair[0]) << 8 | u32::from(pair.get(1).copied().unwrap_or(0)))
        .sum();
    while sum > 0xffff {
        sum = (sum & 0xffff) + (sum >> 16);
    }
    !(sum as u16)
}

/// A broadcast DHCPDISCOVER from `mac` (RFC 2131), its answer asked for as
/// a broadcast, in an Ethernet II frame.
pub fn discover(mac: [u8; 6], transaction: u32) -> Vec<u8> {
    let mut dhcp = Vec::with_capacity(300);
    dhcp.extend([1, 1, 6, 0]);
    dhcp.extend(transaction.to_be_bytes());
    dhcp.extend([0, 0, 0x80, 0]);
    dhcp.extend([0; 16]);
    dhcp.extend(mac);
    dhcp.resize(236, 0);
    dhcp.extend([99, 130, 83, 99]);
    dhcp.extend([53, 1, 1]);
    dhcp.extend([55, 3, 1, 3, 6]);
    dhcp.push(255);
    dhcp.resize(300, 0);

    let udp = (8 + dhcp.len()) as u16;
    let mut ip = Vec::with_capacity(20);
    ip.extend([0x45, 0]);
    ip.extend((20 + udp).to_be_bytes());
    ip.extend([0, 0, 0, 0, 64, 17, 0, 0]);
    ip.extend([0; 4]);
    ip.extend([255; 4]);
    let sum = checksum(&ip);
    ip[10..12].copy_from_slice(&sum.to_be_bytes());

    let mut frame = Vec::with_capacity(14 + 28 + dhcp.len());
    frame.extend([255; 6]);
    frame.extend(mac);
    frame.extend([8, 0]);
    frame.extend(ip);
    frame.extend([0, 68, 0, 67]);
    frame.extend(udp.to_be_bytes());
    // No UDP checksum, which IPv4 allows.
    frame.extend([0, 0]);
    frame.extend(dhcp);
    frame
}

/// Whether `frame` is a DHCPOFFER to `mac` for `transaction`.
pub fn is_offer(frame: &[u8], mac: [u8; 6], transaction: u32) -> bool {
    let Some(ip) = frame
        .get(14..)
        .filter(|_| frame[12..14] == [8, 0])
        .filter(|ip| ip.len() >= 20 && ip[0] >> 4 == 4 && ip[9] == 17)
    else {
        return false;
    };
    let header = usize::from(ip[0] & 15) * 4;
    let Some(udp) = ip
        .get(header..)
        .filter(|udp| header >= 20 && udp.len() >= 8)
    else {
        return false;
    };
    let dhcp = &udp[8..];
    if udp[..4] != [0, 67, 0, 68]
        || dhcp.len() < 240
        || dhcp[0] != 2
        || dhcp[4..8] != transaction.to_be_bytes()
        || dhcp[28..34] != mac
        || dhcp[236..240] != [99, 130, 83, 99]
    {
        return false;
    }
    let mut options = &dhcp[240..];
    loop {
        match options {
            [0, rest @ ..] => options = rest,
            [255, ..] | [] | [_] => return false,
            [53, 1, kind, ..] => return *kind == 2,
            [_, length, rest @ ..] => match rest.get(usize::from(*length)..) {
                Some(rest) => options = rest,
                None => return false,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAC: [u8; 6] = [2, 1, 2, 3, 4, 5];

    /// The offer a server would send back for [`discover`]'s frame.
    fn offer() -> Vec<u8> {
        let mut frame = discover(MAC, 0x1234_5678);
        frame[34..38].copy_from_slice(&[0, 67, 0, 68]);
        frame[42] = 2;
        // Its message type, after the 14 + 20 + 8 + 240 bytes before it.
        frame[284] = 2;
        frame
    }

    #[test]
    fn a_discover_is_a_whole_broadcast_frame_with_a_right_header_checksum() {
        let frame = discover(MAC, 7);
        assert_eq!(frame.len(), 342);
        assert_eq!(frame[..6], [255; 6]);
        assert_eq!(frame[6..12], MAC);
        assert_eq!(checksum(&frame[14..34]), 0, "the header sums to nothing");
        assert_eq!(frame[16..18], 328u16.to_be_bytes());
        assert_eq!(frame[38..40], 308u16.to_be_bytes());
        assert!(!is_offer(&frame, MAC, 7), "its own echo is no answer");
    }

    #[test]
    fn only_an_offer_for_this_card_and_question_is_one() {
        let frame = offer();
        assert!(is_offer(&frame, MAC, 0x1234_5678));
        assert!(!is_offer(&frame, MAC, 1));
        assert!(!is_offer(&frame, [9; 6], 0x1234_5678));
        let mut nak = frame.clone();
        nak[284] = 6;
        assert!(!is_offer(&nak, MAC, 0x1234_5678));
        for length in 0..frame.len() {
            // A frame cut anywhere is read safely.
            is_offer(&frame[..length], MAC, 0x1234_5678);
        }
    }

    #[test]
    fn only_an_answer_passes_and_each_failure_says_which() {
        let heard = Seen {
            scans: 1,
            networks: 4,
            strongest_dbm: Some(-48),
            ..Seen::default()
        };
        let answered = Seen {
            joined: true,
            offer: true,
            ..heard
        };
        assert!(answered.passed());
        assert!(answered.line().contains("PASS"));
        for (seen, words) in [
            (Seen::default(), "heard nothing"),
            (heard, "did not join in time"),
            (
                Seen {
                    scan_only: true,
                    ..heard
                },
                "Save a network",
            ),
            (
                Seen {
                    not_in_range: true,
                    ..heard
                },
                "was not heard",
            ),
            (
                Seen {
                    wrong_password: true,
                    ..heard
                },
                "password",
            ),
            (
                Seen {
                    joined: true,
                    ..heard
                },
                "gave no address",
            ),
            (
                Seen {
                    broken: true,
                    ..answered
                },
                "stopped answering",
            ),
        ] {
            assert!(!seen.passed());
            assert!(!seen.line().contains("PASS"), "{}", seen.line());
            assert!(seen.line().contains(words), "{}", seen.line());
        }
    }
}
