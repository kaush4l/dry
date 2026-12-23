//! action.rs: the one action a model may name in an answer, and the step it becomes on the screen.

use serde::{Deserialize, Serialize};

use crate::looped::Seen;
use crate::place::Point;

/// As the model writes it: `{"do": "click", "element": 3}` or `{"do": "click", "x": 120, "y": 48}`.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Action {
    Move(Spot),
    Click(Spot),
    DoubleClick(Spot),
    Drag { from: Spot, to: Spot },
    Scroll { at: Spot, lines: i32 },
    Type { words: String },
    Key { key: Key },
    Done { say: String },
}

/// A place: an element by its number, or a pixel of the picture.
#[derive(Debug, Clone, Copy, PartialEq, Default, Deserialize, Serialize)]
pub struct Spot {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub element: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub x: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub y: Option<f64>,
}

/// The keys there are. Escape is not one: it is the person's, to stop. Nor is any that copies,
/// pastes, quits or leaves the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Key {
    Return,
    Tab,
    Delete,
    Left,
    Right,
    Up,
    Down,
    SelectAll,
    Undo,
}

/// The same action with its places on the screen, in points.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    Move { at: Point },
    Click { at: Point, times: u32 },
    Drag { from: Point, to: Point },
    Scroll { at: Point, lines: i32 },
    Type { words: String },
    Key { key: Key },
}

pub const HOW: &str = r#"{"do": "click", PLACE}
{"do": "double_click", PLACE}
{"do": "drag", "from": {PLACE}, "to": {PLACE}}
{"do": "scroll", "at": {PLACE}, "lines": 3}
{"do": "type", "words": "…"}   (into the field that has the cursor: click it first)
{"do": "key", "key": "return"}   (return, tab, delete, left, right, up, down, select_all, undo)
{"do": "done", "say": "…"}   (when the task is done, or cannot be)"#;

impl Action {
    /// The first action in a model's answer, whatever it wrote around it.
    pub fn read(answer: &str) -> Result<Action, String> {
        let from = answer.find('{').ok_or("the answer holds no action")?;
        let mut parts = serde_json::Deserializer::from_str(&answer[from..]).into_iter::<Action>();
        parts.next().ok_or("the answer holds no action")?.map_err(|problem| format!("the action could not be read: {problem}"))
    }

    /// None for `done`.
    pub fn step(&self, seen: &Seen) -> Result<Option<Step>, String> {
        let step = match self {
            Action::Move(spot) => Step::Move { at: spot.on_screen(seen)? },
            Action::Click(spot) => Step::Click { at: spot.on_screen(seen)?, times: 1 },
            Action::DoubleClick(spot) => Step::Click { at: spot.on_screen(seen)?, times: 2 },
            Action::Drag { from, to } => Step::Drag { from: from.on_screen(seen)?, to: to.on_screen(seen)? },
            Action::Scroll { at, lines } => Step::Scroll { at: at.on_screen(seen)?, lines: *lines },
            Action::Type { words } => Step::Type { words: words.clone() },
            Action::Key { key } => Step::Key { key: *key },
            Action::Done { .. } => return Ok(None),
        };
        Ok(Some(step))
    }
}

impl Step {
    /// Where the pointer goes, each place it presses or lets go.
    pub fn places(&self) -> Vec<Point> {
        match self {
            Step::Move { at } | Step::Click { at, .. } | Step::Scroll { at, .. } => vec![*at],
            Step::Drag { from, to } => vec![*from, *to],
            Step::Type { .. } | Step::Key { .. } => Vec::new(),
        }
    }
}

impl Spot {
    pub fn on_screen(&self, seen: &Seen) -> Result<Point, String> {
        if let Some(number) = self.element {
            let element = seen.elements.iter().find(|element| element.number == number).ok_or(format!("there is no element {number}"))?;
            return Ok(element.at.middle());
        }
        let (Some(x), Some(y)) = (self.x, self.y) else { return Err("the action names no place".into()) };
        seen.frame.on_screen(x, y).ok_or(format!("({x}, {y}) is outside the picture"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_action_is_read_out_of_whatever_the_model_wrote_around_it() {
        let click = Action::Click(Spot { x: Some(12.0), y: Some(40.5), element: None });
        for answer in [r#"{"do": "click", "x": 12, "y": 40.5}"#, "I press it.\n```json\n{\"do\":\"click\",\"x\":12,\"y\":40.5}\n```\nDone."] {
            assert_eq!(Action::read(answer), Ok(click.clone()));
        }
        assert!(Action::read("I cannot.").is_err());
        assert!(Action::read(r#"{"do": "run", "command": "ls"}"#).is_err());
        assert!(Action::read(r#"{"do": "key", "key": "escape"}"#).is_err());
    }
}
