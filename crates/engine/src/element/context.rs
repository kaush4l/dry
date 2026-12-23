//! element/context.rs: # Context. What the engine is given to know for this request: when it was
//! asked, how full this prompt is, and what each of its artifacts says about itself: a line, or a
//! part of its own when it is more.
//!
//! A model's server reads a prompt again from the first character that is not as it was, and that is
//! most of what a step costs. So nothing here changes that has no need to: the time is that of the
//! request, and the length is said in tenths of what the model can read.
//!
//! ```text
//! Asked at: 2026-12-22 21:40 -05:00
//! Prompt length: under 10% of 65536 tokens
//! theme: Default, light
//!
//! ## plan
//! 1. plan: done. A to-do list in two files.
//! …
//! ```

use chrono::{DateTime, Local};

use crate::compact::Length;
use crate::element::Element;
use crate::tool::{Part, artifacts};

pub struct Context {
    pub asked: DateTime<Local>,
    /// What each artifact made from a file says: its name, its text.
    pub texts: Vec<(String, String)>,
    pub parts: Vec<Part>,
    /// Set by the engine once the prompt is counted.
    pub length: Option<Length>,
    /// Set when the prompt is nearly full and nothing more can be summed up: what fills it.
    pub filled: Option<String>,
}

impl Element for Context {
    fn title(&self) -> &'static str {
        "Context"
    }
    fn hint(&self) -> &'static str {
        "when this was asked, how full the prompt is, and what each artifact says about itself"
    }
    fn write(&self) -> String {
        let length = self.length.as_ref().map_or("unknown".to_string(), Length::roughly);
        let mut lines = vec![format!("Asked at: {}", self.asked.format("%Y-%m-%d %H:%M %:z")), format!("Prompt length: {length}")];
        lines.extend(self.filled.clone());
        let mut long = Vec::new();
        let live = self.parts.iter().flat_map(|part| artifacts(part, "")).map(|(path, artifact)| (path, artifact.context.as_ref().map(|live| live.context()).unwrap_or_default()));
        for (path, said) in self.texts.iter().cloned().chain(live) {
            match said.trim_end() {
                "" => {}
                line if !line.contains('\n') => lines.push(format!("{path}: {line}")),
                said => long.push(format!("\n## {path}\n{said}")),
            }
        }
        lines.extend(long);
        lines.join("\n")
    }
}
