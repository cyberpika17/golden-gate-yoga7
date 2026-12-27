//! The picture shown over the guest's on the cursor plane.
use super::*;

/// The buffer's row, whose controller is 41, on a 1920x1200 panel.
const ROW: u32 = 256 * BYTES_PER_PIXEL;
const PLACE: (i32, i32) = (832, 986);

/// A laptop whose GPU amdgpu drives: its panel is connector 51.
fn laptop() -> Card {
    let mut card = Card::new(vec![mode(1920, 1200, PREFERRED)]);
    card.driver = b"amdgpu";
    card.ports = [(11, 1), (14, 1)];
    card.pitches = vec![1920 * 4, 1920 * 4, 1920 * 4, ROW, ROW];
    card
}

fn take(card: &mut Card) -> Display<&mut Card> {
    Display::take(card, (1920, 1200)).unwrap()
}

#[test]
fn it_is_put_on_the_plane_once_then_moved() {
    let mut card = laptop();
    let mut display = take(&mut card);
    // Without a key nothing is asked of the plane.
    display.hide_bar().unwrap();
    assert_eq!(display.drm.cursors, []);
    assert_eq!(display.show_bar(|x, y| y << 16 | x), Ok(true));
    let handle = display.bar.as_ref().unwrap().handle;
    assert_eq!(
        display.drm.cursors,
        [(41, BAR_HIDDEN, handle), (41, PLACE, handle)]
    );
    let drawn = &display.drm.memory[3];
    let at = |x: usize, y: usize| {
        let at = y * ROW as usize + x * 4;
        u32::from_le_bytes(drawn[at..at + 4].try_into().unwrap())
    };
    assert_eq!([at(0, 0), at(255, 0), at(7, 63)], [0, 255, 63 << 16 | 7]);
    display.drm.cursors.clear();
    assert_eq!(display.show_bar(|_, _| 1), Ok(true));
    display.hide_bar().unwrap();
    assert_eq!(display.show_bar(|_, _| 2), Ok(true));
    assert_eq!(
        display.drm.cursors,
        [
            (41, PLACE, handle),
            (41, BAR_HIDDEN, handle),
            (41, PLACE, handle)
        ]
    );
    // One buffer for all, and no flip or mode set for any.
    assert_eq!(display.drm.memory.len(), 4);
    assert_eq!((display.drm.flip_requests, display.drm.mode_sets), (0, 1));
    assert!(!display.queued());
    display.release();
    assert_eq!((card.cursor, card.unmapped), (None, 4));
    assert!(card.destroyed.contains(&handle));
}

#[test]
fn it_shows_only_on_a_lit_unscaled_panel_of_amdgpu_at_once() {
    let mut external = laptop();
    external.ports[1] = (11, 1);
    let mut other = laptop();
    other.driver = b"i915";
    for mut card in [external, other] {
        assert_eq!(take(&mut card).show_bar(|_, _| 0), Ok(false));
        assert_eq!((card.cursors.len(), card.memory.len()), (0, 3));
    }
    let mut card = laptop();
    let mut display = take(&mut card);
    display.drm.immediate = false;
    assert_eq!(display.show_bar(|_, _| 0), Ok(false));
    display.drm.immediate = true;
    let native = display.heads[0].mode;
    display.heads[0].scaling = Some(Scaling {
        property: None,
        native,
    });
    assert_eq!(display.show_bar(|_, _| 0), Ok(false));
    display.heads[0].scaling = None;
    display.set_power(false).unwrap();
    assert_eq!(display.show_bar(|_, _| 0), Ok(false));
    assert_eq!(display.drm.cursors, []);
}

/// Whatever is refused, the buffer goes back, no cursor stays and frames
/// still show.
#[test]
fn a_refusal_gives_the_buffer_back_and_frames_still_show() {
    type Break = fn(&mut Card);
    let refusals: [(Break, Error); 4] = [
        (
            |card| card.cursor_refused_after = Some(0),
            Error::Request(-22),
        ),
        (
            |card| card.cursor_refused_after = Some(1),
            Error::Request(-22),
        ),
        (|card| card.map_refusals = 1, Error::Map),
        (|card| card.pitches[3] = ROW + 256, Error::InvalidBuffer),
    ];
    for (refuse, error) in refusals {
        let mut card = laptop();
        let mut display = take(&mut card);
        refuse(display.drm);
        assert_eq!(display.show_bar(|_, _| 0), Err(error));
        assert!(display.bar.is_none());
        assert_eq!(display.drm.cursor, None);
        assert_eq!(display.drm.destroyed.len(), 1);
        assert_eq!(display.drm.unmapped, display.drm.memory.len() - 3);
        display.present(&vec![7; 1920 * 1200 * 4]).unwrap();
        assert_eq!(display.drm.flips.len(), 1);
    }
    // A refused hide takes the buffer off the plane.
    let mut card = laptop();
    let mut display = take(&mut card);
    display.drm.cursor_refused_after = Some(2);
    assert_eq!(display.show_bar(|_, _| 0), Ok(true));
    assert_eq!(display.hide_bar(), Err(Error::Request(-22)));
    assert_eq!((display.drm.cursor, display.drm.destroyed.len()), (None, 1));
}

/// The card refuses to be set or turned off with a cursor on it, so the
/// buffer goes before, and the next key after the wake makes another.
#[test]
fn display_sleep_takes_it_off_first() {
    let mut card = laptop();
    let mut display = take(&mut card);
    assert_eq!(display.show_bar(|_, _| 0), Ok(true));
    display.set_power(false).unwrap();
    assert_eq!((display.drm.set, display.drm.cursor), (None, None));
    assert_eq!((display.drm.unmapped, display.drm.destroyed.len()), (1, 1));
    // Its time ends in the dark: nothing is left to hide.
    let asked = display.drm.cursors.len();
    display.hide_bar().unwrap();
    display.set_power(true).unwrap();
    assert_eq!(display.drm.cursors.len(), asked);
    assert_eq!(display.show_bar(|_, _| 0), Ok(true));
    assert_eq!(display.drm.cursors.len(), asked + 2);
}
