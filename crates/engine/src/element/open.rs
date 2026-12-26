//! element/open.rs: # Open. All that the model has open, as it is now: each skill with the tools it brings,
//! what the artifacts say of themselves, files, and what its calls gave (`element/history.rs`).
//!
//! ```text
//! # Open
//! ## python-app
//! {the skill's text}
//! Tools:
//! files.open(path): …
//!
//! ## files
//! Your folder is /home/user/dev/chat. …
//!
//! ## result 4: terminal.run(python3 brew.py Sencha)
//! ```
//!
//! An artifact speaks here while one of its tools stands in the prompt, and one that has something the model
//! must see says so at any time (`Live::stands`): a file that is open, a piece that the person sees.

use crate::cycle::Tells;
use crate::element::history::cut;
use crate::element::tools::{Tools, about};
use crate::skill::{Skill, without_example};
use crate::tool::{Artifact, artifacts};

/// Beside `tools`, which has the parts and the skills.
#[derive(Default)]
pub struct Open {
    /// What each artifact made from a file says: its name, its text.
    pub texts: Vec<(String, String)>,
    /// The most characters any artifact may have in this prompt, when there is no room for all.
    pub most: Option<usize>,
}

impl Open {
    /// Every part that stands open, one under the other; empty when nothing is.
    pub fn write(&self, tools: &Tools) -> String {
        self.skills(tools).into_iter().chain(self.artifacts(tools)).collect::<Vec<_>>().join("\n\n")
    }

    /// The same, each part with its title.
    pub fn parts(&self, tools: &Tools) -> Vec<(String, String)> {
        let title = |text: &str| text.lines().next().unwrap_or_default().trim_start_matches("## ").to_string();
        self.skills(tools).into_iter().chain(self.artifacts(tools)).map(|text| (title(&text), text)).collect()
    }

    /// The skills, each with its tools. One that two of them bring stands under the first.
    fn skills(&self, tools: &Tools) -> Vec<String> {
        let mut told: Vec<String> = Vec::new();
        let skills = &tools.skills;
        let always = skills.always.iter().map(|skill| (skill, true));
        always.chain(skills.all_open().into_iter().map(|skill| (skill, skills.is_shown(&skill.name)))).map(|(skill, is_shown)| {
            if !is_shown {
                return format!("## {}\n(open, and not shown: there is no room for it. Close it, or what else you do not need.)", skill.name);
            }
            let mut brought = if tools.are_beside { Vec::new() } else { tools.brought(&skill.tools) };
            brought.retain(|(name, _)| !told.contains(name));
            told.extend(brought.iter().map(|(name, _)| name.clone()));
            whole(skill, &brought.into_iter().map(|(_, line)| line).collect::<Vec<_>>())
        }).collect()
    }

    /// What the artifacts say of themselves.
    pub fn artifacts(&self, tools: &Tools) -> Vec<String> {
        let texts = self.texts.iter().cloned();
        let every = tools.every();
        let has_tools = |path: &str| every.iter().any(|tool| tool.name.starts_with(&format!("{path}.")) && tools.stands(&tool.name));
        let live = tools.parts.iter().flat_map(|part| artifacts(part, "")).filter_map(|(path, artifact)| {
            let live = artifact.context.as_ref().filter(|live| live.stands() || has_tools(&path))?;
            // (Of one whose tools stand in every prompt it is told there.)
            let about = (!tools.stands_whole(&path)).then(|| changing(artifact)).flatten();
            let said: Vec<String> = about.into_iter().chain([live.context()]).filter(|said| !said.trim().is_empty()).collect();
            Some((path, said.join("\n")))
        });
        texts.chain(live).filter_map(|(path, said)| {
            let said = cut(said.trim_end(), self.most.unwrap_or(usize::MAX), None);
            // (A skill and what its tools work in may have one name.)
            let now = if tools.skills.is_shown(&path) || tools.skills.always.iter().any(|skill| skill.name == path) { " now" } else { "" };
            (!said.is_empty()).then(|| format!("## {path}{now}\n{said}"))
        }).collect()
    }
}

/// What an artifact is, where that is another by where the engine works.
fn changing(artifact: &Artifact) -> Option<String> {
    artifact.context.as_ref()?.description().map(|_| about(artifact, Tells::Whole))
}

fn whole(skill: &Skill, tools: &[String]) -> String {
    let (text, _) = without_example(&skill.content);
    let tools = if tools.is_empty() { String::new() } else { format!("Tools:\n{}", tools.join("\n")) };
    [format!("## {}", skill.name), text.trim().to_string(), tools].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join("\n")
}
