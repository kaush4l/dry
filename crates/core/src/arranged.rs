//! How the person arranged the app: where its window is and how large, and
//! the size of each pane whose edge they dragged. Kept as `window`.
//!
//! ```markdown
//! ## window
//! - left: 120
//! - top: 60
//! - width: 1500
//! - height: 940
//! - fills: screen
//! - screen: 37d8832a-2d66-02ca-b9f7-8f30a301b230
//!
//! ## panes
//! - chat-talk: 520
//! - chat-terminal: 300, folded
//! ```
//!
//! A pane is named as `ui/panes.md` names it, or `left` or `right` for a
//! column of the frame: never by a theme, so a size stays when the theme
//! changes. One left out opens at the size its file gives. Whether a size
//! is within a pane's bounds is asked when it is drawn (`Pane::wants`),
//! since the bounds may have changed since.
//!
//! Why not in the preferences: this changes at every drag, theirs when the
//! person picks something.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::Document;
use crate::document::read_struct;

/// The document.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Arranged {
    #[serde(default, skip_serializing_if = "Spot::is_empty")]
    pub window: Spot,
    /// What is kept of each pane, in words: `Kept` reads them.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub panes: BTreeMap<String, String>,
    #[serde(skip)]
    pub notes: Vec<String>,
}

/// Where the window is on its screen, and how large, in px: as words, as
/// every document holds a value.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Spot {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub left: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub top: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<String>,
    /// "screen": it was full screen; "window": as large as a window gets.
    /// The sizes are then those it goes back to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fills: Option<String>,
    /// Which screen, by the name the system gives it for good.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screen: Option<String>,
}

impl Spot {
    fn is_empty(&self) -> bool {
        *self == Spot::default()
    }

    /// The window's left, top, width and height; `None` unless all four
    /// are numbers and it has some size.
    pub fn rect(&self) -> Option<[f32; 4]> {
        let read = |words: &Option<String>| words.as_deref()?.trim().parse::<f32>().ok().filter(|number| number.is_finite());
        let rect = [read(&self.left)?, read(&self.top)?, read(&self.width)?, read(&self.height)?];
        (rect[2] > 0. && rect[3] > 0.).then_some(rect)
    }
}

/// What is kept of one pane.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Kept {
    /// The size the person gave it, in px.
    pub size: Option<f32>,
    /// It is put away.
    pub is_folded: bool,
}

/// The word for a pane that is put away.
const FOLDED: &str = "folded";

impl Kept {
    fn read(words: &str) -> Option<Kept> {
        let mut kept = Kept::default();
        for word in words.split(',').map(str::trim) {
            match word {
                FOLDED => kept.is_folded = true,
                word => kept.size = Some(word.parse::<f32>().ok().filter(|size| size.is_finite() && *size > 0.)?),
            }
        }
        Some(kept)
    }

    fn written(&self) -> String {
        let size = self.size.map(|size| size.round().to_string());
        size.into_iter().chain(self.is_folded.then(|| FOLDED.to_string())).collect::<Vec<_>>().join(", ")
    }
}

impl Arranged {
    /// What is kept of the pane `name`; as shipped, when nothing is.
    pub fn pane(&self, name: &str) -> Kept {
        self.panes.get(name).and_then(|words| Kept::read(words)).unwrap_or_default()
    }

    /// Keep this of the pane `name`; as shipped, it needs no line.
    pub fn keep_pane(&mut self, name: &str, kept: Kept) {
        match kept == Kept::default() {
            true => self.panes.remove(name),
            false => self.panes.insert(name.to_string(), kept.written()),
        };
    }
}

impl Document for Arranged {
    fn from_tree(tree: Value) -> Arranged {
        let (mut arranged, mut notes): (Arranged, _) = read_struct(tree);
        // A line that says no size is left out, and the pane opens as shipped.
        arranged.panes.retain(|name, words| {
            let is_read = Kept::read(words).is_some();
            if !is_read {
                notes.push(format!("[panes] {name}: `{words}`: a size in px, `folded`, or both"));
            }
            is_read
        });
        arranged.notes = notes;
        arranged
    }

    fn to_tree(&self) -> Value {
        serde_json::to_value(self).expect("names and words are text, so it is always a tree")
    }

    fn notes(&mut self) -> &mut Vec<String> {
        &mut self.notes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_written_reads_back_the_same_in_every_format() {
        let mut arranged = Arranged::default();
        arranged.window = Spot { left: Some("-20".into()), top: Some("60".into()), width: Some("1500".into()), height: Some("940".into()), fills: None, screen: Some("a-screen".into()) };
        arranged.keep_pane("chat-talk", Kept { size: Some(520.4), is_folded: false });
        arranged.keep_pane("chat-terminal", Kept { size: Some(300.), is_folded: true });
        arranged.keep_pane("chat-files", Kept { size: None, is_folded: true });
        for file_name in crate::format::file_names("window") {
            let text = arranged.to_file(&file_name).unwrap();
            let read = Arranged::from_file(&file_name, &text).unwrap();
            assert_eq!(read, arranged, "{file_name}: {text}");
            assert_eq!(read.window.rect(), Some([-20., 60., 1500., 940.]));
            assert_eq!(read.pane("chat-talk"), Kept { size: Some(520.), is_folded: false });
            assert_eq!(read.pane("chat-files"), Kept { size: None, is_folded: true });
        }
        // As shipped again, a pane has no line.
        arranged.keep_pane("chat-talk", Kept::default());
        assert!(!arranged.panes.contains_key("chat-talk"));
    }

    #[test]
    fn a_line_that_cannot_be_read_is_said_and_the_rest_is_kept() {
        let read = Arranged::from_file("window.md", "## window\n- left: here\n- top: 1\n- width: 9\n- height: 9\n\n## panes\n- chat-talk: wide\n- left: 260\n").unwrap();
        assert_eq!(read.window.rect(), None);
        assert_eq!(read.pane("left").size, Some(260.));
        assert_eq!(read.pane("chat-talk"), Kept::default());
        assert_eq!(read.notes, ["[panes] chat-talk: `wide`: a size in px, `folded`, or both"]);
    }
}
