//! events.rs: a step as the single presses and moves it is made of.

use hands::{Key, Point, Step};
use objc2_core_foundation::{CFRetained, CGPoint};
use objc2_core_graphics::{CGEvent, CGEventField, CGEventFlags, CGEventType, CGMouseButton, CGScrollEventUnit};

/// How many places a drag passes on its way: some apps begin one only after a few.
const DRAG_PLACES: i32 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pointer {
    Moved,
    Down,
    Dragged,
    Up,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Pointer {
        what: Pointer,
        at: Point,
        clicks: u32,
    },
    Wheel {
        at: Point,
        lines: i32,
    },
    /// `words` is what the key writes; `code` is which key it is on the board.
    Key {
        code: u16,
        words: String,
        is_down: bool,
        is_command: bool,
    },
}

pub fn events(step: &Step) -> Vec<Event> {
    let pointer = |what, at, clicks| Event::Pointer { what, at, clicks };
    match step {
        Step::Move { at } => vec![pointer(Pointer::Moved, *at, 0)],
        Step::Click { at, times } => {
            let presses = (1..=*times).flat_map(|clicks| [pointer(Pointer::Down, *at, clicks), pointer(Pointer::Up, *at, clicks)]);
            std::iter::once(pointer(Pointer::Moved, *at, 0)).chain(presses).collect()
        }
        Step::Drag { from, to } => {
            let between = |part: i32| {
                let part = part as f64 / DRAG_PLACES as f64;
                Point { x: from.x + (to.x - from.x) * part, y: from.y + (to.y - from.y) * part }
            };
            let mut all = vec![pointer(Pointer::Moved, *from, 0), pointer(Pointer::Down, *from, 1)];
            all.extend((1..=DRAG_PLACES).map(|part| pointer(Pointer::Dragged, between(part), 1)));
            all.push(pointer(Pointer::Up, *to, 1));
            all
        }
        Step::Scroll { at, lines } => vec![pointer(Pointer::Moved, *at, 0), Event::Wheel { at: *at, lines: *lines }],
        // Each letter carries itself, so it does not matter how the person's keyboard is laid out.
        Step::Type { words } => words.chars().flat_map(|letter| key(0, &letter.to_string(), false)).collect(),
        Step::Key { key: named } => {
            let (code, words, is_command) = on_the_board(*named);
            key(code, words, is_command).into()
        }
    }
}

fn key(code: u16, words: &str, is_command: bool) -> [Event; 2] {
    [true, false].map(|is_down| Event::Key { code, words: words.into(), is_down, is_command })
}

/// Apple's number for a key, what it writes, and whether ⌘ is held.
fn on_the_board(key: Key) -> (u16, &'static str, bool) {
    match key {
        Key::Return => (36, "\r", false),
        Key::Tab => (48, "\t", false),
        Key::Delete => (51, "\u{7f}", false),
        Key::Left => (123, "\u{f702}", false),
        Key::Right => (124, "\u{f703}", false),
        Key::Down => (125, "\u{f701}", false),
        Key::Up => (126, "\u{f700}", false),
        Key::SelectAll => (0, "a", true),
        Key::Undo => (6, "z", true),
    }
}

/// The system's own event, ready to be sent. Making one sends nothing.
pub fn for_the_system(event: &Event) -> Result<CFRetained<CGEvent>, String> {
    let made = match event {
        Event::Pointer { what, at, .. } => {
            let kind = match what {
                Pointer::Moved => CGEventType::MouseMoved,
                Pointer::Down => CGEventType::LeftMouseDown,
                Pointer::Dragged => CGEventType::LeftMouseDragged,
                Pointer::Up => CGEventType::LeftMouseUp,
            };
            CGEvent::new_mouse_event(None, kind, CGPoint { x: at.x, y: at.y }, CGMouseButton::Left)
        }
        Event::Wheel { lines, .. } => CGEvent::new_scroll_wheel_event2(None, CGScrollEventUnit::Line, 1, -lines, 0, 0),
        Event::Key { code, is_down, .. } => CGEvent::new_keyboard_event(None, *code, *is_down),
    };
    let made = made.ok_or("macOS could not make the event")?;
    match event {
        Event::Pointer { clicks, .. } => CGEvent::set_integer_value_field(Some(&made), CGEventField::MouseEventClickState, *clicks as i64),
        Event::Wheel { at, .. } => CGEvent::set_location(Some(&made), CGPoint { x: at.x, y: at.y }),
        Event::Key { words, is_command, .. } => {
            // Set each time: a new event starts with whatever the person is holding down.
            CGEvent::set_flags(Some(&made), if *is_command { CGEventFlags::MaskCommand } else { CGEventFlags::empty() });
            if !is_command {
                let units: Vec<u16> = words.encode_utf16().collect();
                // SAFETY: the list lives through the call, and its length is its own.
                unsafe { CGEvent::keyboard_set_unicode_string(Some(&made), units.len() as u64, units.as_ptr()) };
            }
        }
    }
    Ok(made)
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: Point = Point { x: 252.5, y: 270.0 };

    #[test]
    fn a_double_click_is_two_presses_the_second_counted_as_the_second() {
        let presses: Vec<(Pointer, u32)> = events(&Step::Click { at: AT, times: 2 })
            .into_iter()
            .map(|event| match event {
                Event::Pointer { what, clicks, .. } => (what, clicks),
                other => panic!("{other:?} in a click"),
            })
            .collect();
        assert_eq!(presses, [(Pointer::Moved, 0), (Pointer::Down, 1), (Pointer::Up, 1), (Pointer::Down, 2), (Pointer::Up, 2)]);
    }

    #[test]
    fn the_systems_event_carries_the_same_place_kind_and_letter() {
        // Made and read back; never sent.
        let click = for_the_system(&events(&Step::Click { at: AT, times: 1 })[1]).unwrap();
        assert_eq!(CGEvent::r#type(Some(&click)), CGEventType::LeftMouseDown);
        assert_eq!(CGEvent::location(Some(&click)), CGPoint { x: 252.5, y: 270.0 });
        let letter = for_the_system(&events(&Step::Type { words: "é".into() })[0]).unwrap();
        let mut units = [0u16; 4];
        let mut count = 0;
        unsafe { CGEvent::keyboard_get_unicode_string(Some(&letter), 4, &mut count, units.as_mut_ptr()) };
        assert_eq!(String::from_utf16_lossy(&units[..count as usize]), "é");
        let wheel = for_the_system(&events(&Step::Scroll { at: AT, lines: 3 })[1]).unwrap();
        assert_eq!(CGEvent::integer_value_field(Some(&wheel), CGEventField::ScrollWheelEventDeltaAxis1), -3);
    }

    #[test]
    fn a_drag_starts_and_ends_exactly_where_it_was_told() {
        let to = Point { x: 300.0, y: 10.0 };
        let all = events(&Step::Drag { from: AT, to });
        assert_eq!(all[1], Event::Pointer { what: Pointer::Down, at: AT, clicks: 1 });
        assert_eq!(all[all.len() - 1], Event::Pointer { what: Pointer::Up, at: to, clicks: 1 });
    }
}
