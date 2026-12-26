//! element/quest.rs: # Asked. What this request is for: what the person said that started it, to the
//! letter. What the model makes of it stands under it, in # Goal (`element/goal.rs`).

use crate::element::Element;
use crate::element::history::cut;

#[derive(Default)]
pub struct Quest {
    pub text: String,
    /// What the person said since, while the work goes on, with what the model is told to do about it.
    pub since: String,
    /// Which message of the history it is, once it is kept: where the rest is read when it is cut.
    pub at: Option<usize>,
    /// The most characters it may have in this prompt, when there is no room for all.
    pub most: Option<usize>,
}

impl Element for Quest {
    fn title(&self) -> &'static str {
        "Asked"
    }
    fn hint(&self) -> &'static str {
        "what the person said that started this request"
    }
    fn write(&self) -> String {
        let most = self.most.unwrap_or(usize::MAX);
        let text = cut(&self.text, most, self.at);
        if self.since.is_empty() { text } else { format!("{text}\n\n{}", cut(&self.since, most, None)) }
    }
}
