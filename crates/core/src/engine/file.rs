//! An engine's file: one Markdown file that is the whole engine.
//!
//! ```markdown
//! Helps with whatever the person asks, with the tools it has.
//!
//! ## model
//! - local
//!
//! ## tools
//! - read
//! - edit
//! - app.save-theme
//!
//! ## request
//! - shorten-at: 75
//! - long: 2000
//!
//! ## mcp
//! - calc: python3 tools/calc.py
//!   - tools: add
//!
//! ## phase: plan
//! - tools: read
//! Read what is there, and say what you will change.
//!
//! ## phase: build
//! Make the change.
//!
//! ## instructions
//! You are the helper. ...
//! ```
//!
//! The first words say what it is for. `## instructions` comes last, and
//! everything under it, headings included, is the prompt exactly as the
//! person wrote it: the code adds nothing to it and takes nothing away.
//!
//! The `## phase: <name>` sections are the stages of its work, in order;
//! most engines have none (`phase.rs` says what a phase is). `## mcp` names
//! the MCP servers whose tools it may use beside dry's own, each with the
//! command that starts it (`served.rs` says all of it); most engines have
//! none of those either. `## request` is when a long run is shortened, and
//! to how many letters each result (`shorten.rs`); left out, it is as above.
//! `## tools` may also name `app`, for the two tools
//! that reach the app's own tools, or one of those directly, as
//! `app.save-theme` (`app.rs`), and `its-own`: the model is a program that
//! does the work with its own tools (`ITS_OWN`). A file is read in three parts:
//!
//! ```text
//!   the file ─┬─ above `## instructions` ─┬─ the phase sections ──► phase::read   (a goal is prose)
//!             │                           └─ the rest ────────────► outline::read (model, tools, request, mcp)
//!             └─ under `## instructions` ─────────────────────────► kept as it is
//! ```

use super::app;
use super::phase::{self, Phase};
use super::served::{self, Server};
use super::shorten::Limits;
use crate::ui::outline;
use serde::{Deserialize, Serialize};

/// The heading the prompt starts under.
const INSTRUCTIONS: &str = "## instructions";

/// The one word in `## tools` that lets a program work with the tools it
/// brings itself, as it does in a terminal. Without it, a program is given
/// the tools the file names and has no others. The tools named beside it are
/// given to it besides.
pub const ITS_OWN: &str = "its-own";

/// One engine, read from its file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Engine {
    /// The file's name, without `.md`.
    pub name: String,
    /// What it is for: the file's first words.
    pub about: String,
    /// The endpoint it asks for by name. `None`: the one the person picked.
    pub model: Option<String>,
    /// The tools it may use, by name.
    pub tools: Vec<String>,
    /// The prompt, word for word.
    pub instructions: String,
    /// The stages of its work, in the file's order. Empty for most engines.
    /// (Left out of the JSON when empty, so an engine without phases is
    /// kept, and crosses into a sealed instance, exactly as before.)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub phases: Vec<Phase>,
    /// The MCP servers whose tools it may use, in the file's order
    /// (`served.rs`). Empty for most engines, and then left out of the
    /// JSON as `phases` is.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mcp: Vec<Server>,
    /// When its run is shortened, and to what (`shorten.rs`). Left out of the
    /// JSON when the file says nothing of it, as `phases` is.
    #[serde(default, skip_serializing_if = "Limits::are_as_built_in")]
    pub request: Limits,
}

impl Engine {
    /// An engine from its file's text, or every mistake in it, each naming
    /// its line.
    pub fn read(name: &str, text: &str) -> Result<Engine, Vec<String>> {
        let mut problems = Vec::new();
        // The file in two parts: the settings, read as an outline, and the
        // prompt, kept as it is.
        let parts = split(text);
        if parts.is_none() {
            problems.push(format!("{name}: no `{INSTRUCTIONS}` section; the prompt goes under it, last in the file"));
        }
        let (settings, instructions) = parts.unwrap_or((text, ""));
        // The phase sections are read apart: a goal is prose, which an
        // outline refuses. Their lines are emptied, so the rest keeps its
        // line numbers.
        let (settings, written) = phase::cut(settings);
        let outline = outline::read(&settings);
        for (line, problem) in &outline.problems {
            problems.push(format!("{name}, line {line}: {problem}"));
        }

        let mut model: Option<String> = None;
        let mut tools: Vec<String> = Vec::new();
        let mut mcp: Vec<Server> = Vec::new();
        let mut request = Limits::default();
        for section in &outline.sections {
            match section.name.as_str() {
                "model" => model = section.lines.first().map(|line| line.key.clone()),
                "tools" => tools = own_tools(name, section, &mut problems),
                "request" => request = Limits::read(name, section, &mut problems),
                "mcp" => mcp = served::read(name, section, &mut problems),
                other => problems
                    .push(format!("{name}, line {}: `## {other}` is not a section an engine has (model, tools, request, mcp, phase: <name>, instructions)", section.number)),
            }
        }
        let servers: Vec<&str> = mcp.iter().map(|server| server.name.as_str()).collect();
        let phases = phase::read(name, &written, &tools, &servers, &mut problems);
        phases_under_the_prompt(name, text, instructions, &mut problems);
        if outline.about.is_empty() {
            problems.push(format!("{name}: say what the engine is for, in the file's first words"));
        }
        if parts.is_some() && instructions.trim().is_empty() {
            problems.push(format!("{name}: `{INSTRUCTIONS}` is empty; the prompt goes under it"));
        }
        if !problems.is_empty() {
            return Err(problems);
        }
        Ok(Engine { name: name.to_string(), about: outline.about, model, tools, instructions: instructions.trim().to_string(), phases, mcp, request })
    }
}

impl Engine {
    /// Whether its model works with the tools it brings itself.
    pub fn has_its_own(&self) -> bool {
        self.tools.iter().any(|tool| tool == ITS_OWN)
    }
}

/// The names a `## tools` section lists: dry's own tools, `app` for the
/// two that reach the app's own tools, and one of the app's tools named
/// directly, `app.save-theme` (`app.rs`). Any other name with a dot is a
/// server's tool, which is named with its server, so it is a mistake
/// here, said with where it goes.
fn own_tools(name: &str, section: &outline::Section, problems: &mut Vec<String>) -> Vec<String> {
    let mut tools = Vec::new();
    for line in &section.lines {
        match line.key.split_once('.') {
            // (`app.` alone never comes this far: it is no name an outline reads.)
            Some((app::APP, _)) => tools.push(line.key.clone()),
            Some((_, tool)) => problems.push(format!(
                "{name}, line {}: `{}` is a server's tool: name it under its server in `## mcp` (`- tools: {tool}`), or in a phase's `- tools:` line",
                line.number, line.key
            )),
            None => tools.push(line.key.clone()),
        }
    }
    tools
}

/// A phase written under `## instructions` would be sent as a part of the
/// prompt and never be a phase, so it is a mistake, named with its line.
fn phases_under_the_prompt(name: &str, text: &str, instructions: &str, problems: &mut Vec<String>) {
    // The prompt is the end of the file, so its first line's number is
    // one more than the lines above it.
    let above = text[..text.len() - instructions.len()].lines().count();
    for (index, line) in instructions.lines().enumerate() {
        if let Some(title) = phase::heading(line) {
            problems.push(format!(
                "{name}, line {}: `## {title}` comes after `{INSTRUCTIONS}`, where everything is the prompt; put the phase above `{INSTRUCTIONS}`",
                above + index + 1
            ));
        }
    }
}

/// The text before the instructions heading, and the text after it.
fn split(text: &str) -> Option<(&str, &str)> {
    let mut at = 0;
    // (`split_inclusive` keeps each line's ending, so the lengths add up to
    // a place in the text.)
    for line in text.split_inclusive('\n') {
        if line.trim().eq_ignore_ascii_case(INSTRUCTIONS) {
            return Some((&text[..at], &text[at + line.len()..]));
        }
        at += line.len();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const HELPER: &str = "Helps with files.\n\n## model\n- local\n\n## tools\n- read\n- edit\n\n## instructions\nYou are the helper.\n\n## Scope\n- Change only what is named.\n";

    #[test]
    fn an_engine_reads_from_its_file() {
        let engine = Engine::read("helper", HELPER).unwrap();
        assert_eq!(engine.about, "Helps with files.");
        assert_eq!(engine.model.as_deref(), Some("local"));
        assert_eq!(engine.tools, ["read", "edit"]);
    }

    #[test]
    fn the_prompt_is_kept_word_for_word_headings_included() {
        let engine = Engine::read("helper", HELPER).unwrap();
        assert_eq!(engine.instructions, "You are the helper.\n\n## Scope\n- Change only what is named.");
    }

    #[test]
    fn model_and_tools_may_be_left_out() {
        let engine = Engine::read("plain", "Just talks.\n\n## instructions\nBe brief.\n").unwrap();
        assert_eq!(engine.model, None);
        assert!(engine.tools.is_empty());
    }

    #[test]
    fn every_mistake_is_said_at_once() {
        let problems = Engine::read("bad", "## steps\n- one\n").unwrap_err();
        assert!(problems.iter().any(|problem| problem.contains("no `## instructions`")), "{problems:?}");
        assert!(problems.iter().any(|problem| problem.contains("`## steps` is not a section")), "{problems:?}");
        assert!(problems.iter().any(|problem| problem.contains("first words")), "{problems:?}");
        let empty = Engine::read("empty", "Says nothing.\n\n## instructions\n").unwrap_err();
        assert!(empty[0].contains("is empty"), "{empty:?}");
        // An empty prompt is said beside the other mistakes, not instead of them.
        let both = Engine::read("both", "Says nothing.\n\n## steps\n- one\n\n## instructions\n").unwrap_err();
        assert_eq!(both.len(), 2, "{both:?}");
    }

    const BUILDER: &str = "Plans a change, makes it, then proves it.

## tools
- read
- write
- run-command

## phase: plan
- tools: read
Read what is there. Change no file.

- Keep the plan short.

## phase: build
- response: call
- tools: read, write
Do the plan one step at a time.

## phase: prove
Run the plan's proof and read it.

## instructions
You are the builder.
";

    #[test]
    fn an_engine_without_phases_reads_as_before_and_is_kept_as_before() {
        let engine = Engine::read("helper", HELPER).unwrap();
        assert!(engine.phases.is_empty());
        // The JSON a kept instance and a sealed step carry has no new field.
        let kept = serde_json::to_string(&engine).unwrap();
        assert_eq!(kept, r#"{"name":"helper","about":"Helps with files.","model":"local","tools":["read","edit"],"instructions":"You are the helper.\n\n## Scope\n- Change only what is named."}"#);
        assert_eq!(serde_json::from_str::<Engine>(&kept).unwrap(), engine);
    }

    #[test]
    fn a_phase_section_reads_its_tools_its_response_and_its_goal_word_for_word() {
        use crate::engine::phase::Response;
        let engine = Engine::read("builder", BUILDER).unwrap();
        let names: Vec<&str> = engine.phases.iter().map(|phase| phase.name.as_str()).collect();
        assert_eq!(names, ["plan", "build", "prove"]);
        let plan = &engine.phases[0];
        assert_eq!((plan.tools.clone(), plan.response), (Some(vec!["read".to_string()]), Response::Reply));
        // The goal is everything after the settings, a list in it too.
        assert_eq!(plan.goal, "Read what is there. Change no file.\n\n- Keep the plan short.");
        let build = &engine.phases[1];
        assert_eq!((build.tools.clone(), build.response), (Some(vec!["read".to_string(), "write".to_string()]), Response::Call));
        assert_eq!(build.goal, "Do the plan one step at a time.");
        // No settings: every tool of the engine's, and a reply allowed.
        assert_eq!((engine.phases[2].tools.clone(), engine.phases[2].response), (None, Response::Reply));
        // The rest of the file reads as it always did.
        assert_eq!(engine.tools, ["read", "write", "run-command"]);
        assert_eq!(engine.instructions, "You are the builder.");
        assert_eq!(serde_json::from_str::<Engine>(&serde_json::to_string(&engine).unwrap()).unwrap(), engine);
    }

    /// The problems of an engine file with this written between `## tools`
    /// (lines 3 to 5) and `## instructions`: the first line here is line 7.
    fn problems_of(phases: &str) -> Vec<String> {
        let text = format!("Builds.\n\n## tools\n- read\n- write\n\n{phases}\n## instructions\nYou are the builder.\n");
        Engine::read("builder", &text).unwrap_err()
    }

    #[test]
    fn every_phase_mistake_names_its_line() {
        assert_eq!(problems_of("## phase: plan\n- steps: 3\nPlan it.\n"), ["builder, line 8: `steps` is not something a phase has (tools, response)"]);
        assert_eq!(
            problems_of("## phase: plan\n- tools: read, fly\nPlan it.\n"),
            ["builder, line 8: `fly` is not in `## tools`; a phase offers only the engine's own tools"]
        );
        assert_eq!(problems_of("## phase: plan\nPlan it.\n\n## phase: Plan\nAgain.\n"), ["builder, line 10: `## phase: Plan` is here twice"]);
        assert_eq!(problems_of("## phase:\nPlan it.\n"), ["builder, line 7: a phase needs a name: `## phase: plan`"]);
        assert_eq!(problems_of("## phase: plan\n- response: maybe\nPlan it.\n"), ["builder, line 8: `response` is `reply` or `call`, not `maybe`"]);
        assert_eq!(problems_of("## phase: plan\n- tools: read\n- tools: write\nPlan it.\n"), ["builder, line 9: `tools` is here twice in `## phase: plan`"]);
        assert_eq!(problems_of("## phase: plan\n- tools: read\n"), ["builder, line 7: `## phase: plan` has no goal; say under it what the phase is for"]);
        assert_eq!(
            problems_of("## phase: plan\n- response: call\nPlan it.\n"),
            ["builder, line 7: every phase has `response: call`, so the engine could never reply; leave it out of one phase"]
        );
        // Each mistake is said, not only the first; and a section that is
        // neither a phase nor one an engine has still names its own line.
        let several = problems_of("## phase: plan\n- steps: 3\n- tools: fly\nPlan it.\n\n## steps\n- one\n");
        assert_eq!(several.len(), 3, "{several:?}");
        assert!(several[0].starts_with("builder, line 12: `## steps` is not a section an engine has (model, tools, request, mcp, phase: <name>, instructions)"), "{several:?}");
    }

    #[test]
    fn a_phase_after_the_instructions_is_a_mistake_named_with_its_line() {
        let text = "Builds.\n\n## tools\n- read\n\n## instructions\nYou are the builder.\n\n## phase: plan\nPlan it.\n";
        let problems = Engine::read("builder", text).unwrap_err();
        assert_eq!(problems, ["builder, line 9: `## phase: plan` comes after `## instructions`, where everything is the prompt; put the phase above `## instructions`"]);
    }

    #[test]
    fn a_mistake_below_a_phase_still_names_its_own_line() {
        let text = "Builds.\n\n## phase: plan\nPlan it.\nIn two lines.\n\n## tools\n- read\nnot a list line\n\n## instructions\nYou are the builder.\n";
        let problems = Engine::read("builder", text).unwrap_err();
        assert_eq!(problems, ["builder, line 9: `not a list line` is not `- key` or `- key: value`"]);
    }
}
