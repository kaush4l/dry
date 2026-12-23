//! The Mac's own editing keys, in a browser on a Mac.
//!
//! The library picks its keys when it is built: a page is not built for a Mac, so it knows Ctrl-A and
//! Ctrl-C alone, whatever computer it is opened on. Here the same actions get the keys a Mac has.
//! Paste is not among them: the browser tells of it by itself.

use gpui::{App, KeyBinding, Keystroke};
use gpui_component::input::{
    Copy, Cut, DeleteToBeginningOfLine, DeleteToNextWordEnd, DeleteToPreviousWordStart, MoveEnd, MoveHome, MoveToEnd, MoveToNextWord, MoveToPreviousWord,
    MoveToStart, Redo, SelectAll, SelectToEnd, SelectToEndOfLine, SelectToNextWordEnd, SelectToPreviousWordStart, SelectToStart, SelectToStartOfLine, Undo,
};

/// A box that is typed in, and a text that is only read: the names the library gives them.
const BOX: Option<&str> = Some("Input");
const READ: Option<&str> = Some("TextView");

pub fn bind(cx: &mut App) {
    if !cx.platform_info().is_mac() {
        return;
    }
    cx.bind_keys([
        KeyBinding::new("cmd-a", SelectAll, READ),
        KeyBinding::new("cmd-c", Copy, READ),
        KeyBinding::new("cmd-a", SelectAll, BOX),
        KeyBinding::new("cmd-c", Copy, BOX),
        KeyBinding::new("cmd-x", Cut, BOX),
        KeyBinding::new("cmd-z", Undo, BOX),
        KeyBinding::new("cmd-shift-z", Redo, BOX),
        KeyBinding::new("cmd-backspace", DeleteToBeginningOfLine, BOX),
        KeyBinding::new("alt-backspace", DeleteToPreviousWordStart, BOX),
        KeyBinding::new("alt-delete", DeleteToNextWordEnd, BOX),
        KeyBinding::new("cmd-left", MoveHome, BOX),
        KeyBinding::new("cmd-right", MoveEnd, BOX),
        KeyBinding::new("cmd-up", MoveToStart, BOX),
        KeyBinding::new("cmd-down", MoveToEnd, BOX),
        KeyBinding::new("alt-left", MoveToPreviousWord, BOX),
        KeyBinding::new("alt-right", MoveToNextWord, BOX),
        KeyBinding::new("shift-cmd-left", SelectToStartOfLine, BOX),
        KeyBinding::new("shift-cmd-right", SelectToEndOfLine, BOX),
        KeyBinding::new("shift-cmd-up", SelectToStart, BOX),
        KeyBinding::new("shift-cmd-down", SelectToEnd, BOX),
        KeyBinding::new("alt-shift-left", SelectToPreviousWordStart, BOX),
        KeyBinding::new("alt-shift-right", SelectToNextWordEnd, BOX),
    ]);
}

/// Keys as a Mac writes them: `⇧⌘S`.
pub fn shown(keys: &Keystroke) -> String {
    let held = keys.modifiers;
    let marks = [(held.control, "⌃"), (held.alt, "⌥"), (held.shift, "⇧"), (held.platform, "⌘")];
    let key = match keys.key.as_str() {
        "enter" => "⏎".to_string(),
        "backspace" => "⌫".to_string(),
        "escape" => "Esc".to_string(),
        "left" => "←".to_string(),
        "right" => "→".to_string(),
        "up" => "↑".to_string(),
        "down" => "↓".to_string(),
        one if one.chars().count() == 1 => one.to_uppercase(),
        word => word[..1].to_uppercase() + &word[1..],
    };
    marks.iter().filter(|(is_held, _)| *is_held).map(|(_, mark)| *mark).collect::<String>() + &key
}

#[cfg(test)]
mod tests {
    use super::*;
    use wasm_bindgen_test::wasm_bindgen_test;

    #[wasm_bindgen_test]
    fn keys_are_written_as_a_mac_writes_them() {
        for (keys, written) in [("cmd-k", "⌘K"), ("cmd-shift-s", "⇧⌘S"), ("ctrl-alt-left", "⌃⌥←"), ("space", "Space")] {
            assert_eq!(shown(&Keystroke::parse(keys).unwrap()), written);
        }
    }
}
