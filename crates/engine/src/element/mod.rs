//! element/mod.rs: one section of the prompt. Each has a title, a hint saying what goes in it, and
//! writes its own body; the engine writes `# {title}` above the body.

pub mod goal;
pub mod history;
pub mod instructions;
pub mod now;
pub mod open;
pub mod quest;
pub mod response;
pub mod skills;
pub mod tools;

pub trait Element {
    fn title(&self) -> &'static str;
    /// The template shows `<!-- hint -->` where the body goes.
    fn hint(&self) -> &'static str;
    /// The body, without the title.
    fn write(&self) -> String;

    fn section(&self) -> String {
        format!("# {}\n{}", self.title(), self.write())
    }

    fn placeholder(&self) -> String {
        format!("# {}\n<!-- {} -->", self.title(), self.hint())
    }
}
