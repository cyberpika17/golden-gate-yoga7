//! The brightness picture Stela draws over the guest's for a moment after a
//! brightness key steps the panel. macOS is shown an external display and
//! has no brightness of it to draw a picture for, as it has for the volume.
//! This is the picture ([`pixel`]) and when it shows ([`Bar`]); the display
//! controller's cursor plane shows it.

/// The picture's size, one the cursor plane of amdgpu's DCN takes: its rows
/// are 64, 128 or 256 pixels.
pub const SIZE: (u32, u32) = (256, 64);
/// How long it stays after the last key.
pub const SHOWN_MILLIS: u64 = 1500;

const SEGMENTS: u32 = 16;
const CORNER: i32 = 16;
/// Premultiplied ARGB, as the cursor plane blends it.
const PLATE: u32 = 0xd018_181a;
const EMPTY: u32 = 0xe04a_4a4e;
const LIT: u32 = 0xffff_ffff;

/// The picture's pixel at `x`, `y` with the first `filled` of its 16
/// segments lit: a dark plate with round corners, a sun and the segments.
pub fn pixel(filled: u32, x: u32, y: u32) -> u32 {
    let (width, height) = SIZE;
    if x >= width || y >= height {
        return 0;
    }
    // How far into the corners' squares, 0 between them.
    let into = |at: u32, size: u32| {
        let (at, size) = (at as i32, size as i32);
        (CORNER - at).max(at - (size - 1 - CORNER)).max(0)
    };
    let (dx, dy) = (into(x, width), into(y, height));
    if dx * dx + dy * dy > CORNER * CORNER {
        return 0;
    }
    if sun(x.abs_diff(28), y.abs_diff(32)) {
        return LIT;
    }
    match x.checked_sub(50) {
        Some(at) if (26..38).contains(&y) && at / 12 < SEGMENTS && at % 12 < 10 => {
            match at / 12 < filled {
                true => LIT,
                false => EMPTY,
            }
        }
        _ => PLATE,
    }
}

/// Whether the pixel `dx` across and `dy` down from the sun's middle is in
/// its disc or one of its eight rays.
fn sun(dx: u32, dy: u32) -> bool {
    let (short, long) = (dx.min(dy), dx.max(dy));
    dx * dx + dy * dy <= 36
        || (short <= 1 && (9..=12).contains(&long))
        || (long - short <= 1 && (7..=8).contains(&long))
}

/// What is due of the picture now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Due {
    /// Show it with this many segments lit.
    Show(u32),
    Hide,
}

/// When the picture shows: from a key until [`SHOWN_MILLIS`] after the last
/// one, and never again once the display refused it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Bar {
    wanted: Option<u32>,
    until: Option<u64>,
    refused: bool,
}

impl Bar {
    /// A key stepped the panel to `filled` stops.
    pub fn want(&mut self, filled: u32) {
        if !self.refused {
            self.wanted = Some(filled);
        }
    }

    /// Whether [`Self::take`] has something due at counter `now`.
    pub fn pending(&self, now: u64) -> bool {
        self.wanted.is_some() || self.until.is_some_and(|until| now >= until)
    }

    /// What is due at counter `now` of `hz`, given once.
    pub fn take(&mut self, now: u64, hz: u64) -> Option<Due> {
        if let Some(filled) = self.wanted.take() {
            let shown = (hz / 1000).saturating_mul(SHOWN_MILLIS);
            self.until = Some(now.saturating_add(shown));
            return Some(Due::Show(filled));
        }
        self.until.take_if(|until| now >= *until)?;
        Some(Due::Hide)
    }

    /// The display refused the picture: nothing is due from here on.
    pub fn refuse(&mut self) {
        *self = Self {
            refused: true,
            ..Self::default()
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn count(filled: u32, color: u32) -> usize {
        let (width, height) = SIZE;
        (0..height)
            .flat_map(|y| (0..width).map(move |x| (x, y)))
            .filter(|&(x, y)| pixel(filled, x, y) == color)
            .count()
    }

    #[test]
    fn the_picture_lights_a_segment_for_each_stop() {
        let (width, height) = SIZE;
        for (x, y) in [(0, 0), (width - 1, 0), (0, height - 1), (width, 0)] {
            assert_eq!(pixel(16, x, y), 0);
        }
        assert_eq!(pixel(0, width / 2, 0), PLATE);
        assert_eq!(pixel(0, 0, height / 2), PLATE);
        for filled in 0..=16 {
            let lit = filled as usize * 120;
            assert_eq!(count(filled, EMPTY), 16 * 120 - lit);
            assert_eq!(count(filled, LIT), count(0, LIT) + lit);
        }
        // Premultiplied: no color is above its alpha.
        for color in [PLATE, EMPTY, LIT] {
            let [alpha, rest @ ..] = color.to_be_bytes();
            assert!(rest.iter().all(|&channel| channel <= alpha));
        }
    }

    #[test]
    fn it_hides_after_the_last_key_and_then_nothing_is_due() {
        let hz = 1_000_000;
        let mut bar = Bar::default();
        assert!(!bar.pending(u64::MAX));
        assert_eq!(bar.take(u64::MAX, hz), None);
        bar.want(15);
        assert!(bar.pending(0));
        assert_eq!(bar.take(0, hz), Some(Due::Show(15)));
        assert!(!bar.pending(1_499_999));
        // A repeat shows the new level and stays its whole time.
        bar.want(14);
        assert_eq!(bar.take(1_000_000, hz), Some(Due::Show(14)));
        assert!(!bar.pending(2_499_999));
        assert_eq!(bar.take(2_499_999, hz), None);
        assert!(bar.pending(2_500_000));
        assert_eq!(bar.take(2_500_000, hz), Some(Due::Hide));
        assert!(!bar.pending(u64::MAX));
    }

    /// A refused picture must leave nothing pending, or the display would
    /// be flushed at every vertical blank.
    #[test]
    fn a_refused_picture_is_never_due_again() {
        let mut bar = Bar::default();
        bar.want(3);
        assert!(bar.take(0, 1000).is_some());
        bar.want(4);
        bar.refuse();
        bar.want(5);
        assert!(!bar.pending(u64::MAX));
        assert_eq!(bar.take(u64::MAX, 1000), None);
    }
}
