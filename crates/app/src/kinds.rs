//! kinds.rs: every kind of thing the app keeps, each declared once in `EVERY`, and the one way a thing of
//! any of them is listed, read, made, changed and removed.
//!
//! ```text
//!   list · read ───────────────► the kind's own `list` and `read`
//!   save · set · remove ─► asked ─► the kind's `plan` ─► Plan ─┬─ run:  what a person asked for (a page's change waits)
//!   (and the old names)                                       └─ keep: what a model asked for, shown and agreed to
//! ```
//!
//! A thing is pointed at by an address, `kind/name#key`: `theme/Sea#dark.color-accent`. An object's own name
//! is a kind too, that of its records: `projects/dry#title`.
//!
//! Who calls (`tools.rs`, `tools/model.rs`, `desk.rs`) runs a `Plan` and knows no kind by its name: what is
//! particular to one stands in its declaration and its two functions. To add a kind is to add it to `EVERY`;
//! the test in `kinds/tests.rs` then takes it through its whole life, by its example.
//!
//! The tools there were for one kind each are still called in files people have (`OLD`): each turns what it
//! was given into the same `Asked`.

mod agents;
mod key;
mod lists;
mod plain;
mod theme;
mod ui;
#[cfg(all(test, not(target_family = "wasm")))]
mod tests;

use std::collections::BTreeMap;

use base64::Engine;
use dry_core::Document;
use dry_core::ui::{Language, Word};
use serde_json::{Value, json};

use crate::state;
use crate::store::Store;
use crate::tools::may::May;
use crate::words;

pub use agents::is_as_shipped;
pub use theme::{copy_of_mine, folder_for, whole as whole_theme};
pub use ui::{folder_of, values, waiting};
#[cfg(all(test, not(target_family = "wasm")))]
pub use theme::values_of;

/// A kind of thing.
pub struct Kind {
    pub name: &'static str,
    /// What it is, in a line.
    pub about: &'static str,
    /// Where the person's own is kept in the state, in a store of files.
    #[allow(dead_code, reason = "the test over every kind reads it")]
    pub kept: &'static str,
    /// Which of the calls it has.
    pub calls: &'static [Does],
    /// Whether a model may see it, and change it, as the app ships. To take one away it is asked as for a change.
    pub see: May,
    pub change: May,
    /// What it keeps is pressed later and calls tools: a file with one of these in it is always shown first.
    pub is_pressed: bool,
    /// What the app ships of it, by name.
    pub ships: fn() -> Vec<String>,
    /// Those that are the person's, by name: made by them, or theirs over one that ships.
    pub theirs: fn(&dyn Store) -> Vec<String>,
    /// Each thing there is, and words on it. Of records: those of the object named.
    pub list: fn(&dyn Store, &str) -> Result<Vec<(String, String)>, String>,
    pub read: fn(&dyn Store, &str) -> Result<Thing, String>,
    /// What a change would do. The same for a trial, for the question to the person and for the change itself.
    pub plan: fn(&dyn Store, &str, &Want) -> Result<Plan, String>,
    /// Why one cannot be removed now: who uses it, a line each.
    pub used_by: fn(&dyn Store, &str) -> Vec<String>,
    /// Saving one sets what is given over what it has, and a text of nothing makes one. Else its text is given whole.
    pub is_over: bool,
    /// An agent is made of it: what everyone can do is compared before and after a change, and what is gained
    /// is always asked about.
    pub gives_rights: bool,
    /// The tool that sets one, for a kind that has such a tool with checks and a mark of its own.
    pub set_by: Option<SetBy>,
    #[allow(dead_code, reason = "the test over every kind reads it")]
    pub example: Example,
}

type SetBy = fn(&str, Option<&str>) -> Result<(&'static str, Value), String>;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Does {
    List,
    Read,
    Save,
    Set,
    Remove,
}
use Does::{List, Read, Remove, Save, Set};

/// One of a kind, as the test over all of them takes it through its life.
#[allow(dead_code, reason = "the test over every kind reads it")]
pub struct Example {
    pub name: &'static str,
    /// Empty for a kind that is only set.
    pub text: &'static str,
    /// A key of it, a value to set, and one it cannot have.
    pub key: Option<(&'static str, &'static str, &'static str)>,
    /// A text it cannot have.
    pub wrong: &'static str,
}

/// What is read of one: its text, and the files beside it.
#[derive(Default)]
pub struct Thing {
    pub text: String,
    pub files: Vec<(String, Vec<u8>)>,
    /// Its values by their keys, where the text does not have each on a line of its own.
    pub values: Option<Vec<(String, String)>>,
    /// What a model is told of it where its text is empty; a page says it in the person's language.
    pub note: String,
}

impl Thing {
    /// Its values, a key and a value each: where it gives none, its lines of `name: value`. One of many lines
    /// stands in the text alone.
    pub fn every_value(&self) -> Vec<(String, String)> {
        let values = self.values.clone().unwrap_or_else(|| {
            let is_a_list = self.text.lines().any(|line| line.starts_with("- "));
            let lines = self.text.lines().filter(|line| !is_a_list || line.starts_with("- "));
            lines.filter_map(|line| line.trim_start_matches("- ").split_once(':')).map(|(name, value)| (name.trim().replacen(' ', ".", 1), value.trim().to_string())).collect()
        });
        values.into_iter().filter(|(_, value)| !value.contains('\n')).collect()
    }
}

/// Whose a thing is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Whose {
    Shipped,
    Yours,
    /// It ships, and what is in use is the person's over it.
    Changed,
}

/// What is wanted of one.
#[derive(Clone, Debug, PartialEq)]
pub enum Want {
    /// Kept with this text. `files`: beside it, in base64; those not given stay. `format`: a new theme's.
    Text { text: String, files: BTreeMap<String, String>, format: Option<String> },
    /// One value changed, or (`None`) taken away.
    Value { key: String, value: Option<String> },
    Gone,
}

impl Want {
    pub fn text(text: &str) -> Want {
        Want::Text { text: text.to_string(), files: BTreeMap::new(), format: None }
    }
}

/// One write.
pub enum Step {
    Write(String, Vec<u8>),
    /// A document: its name, the format of a new one, what it holds, what it leaves as built in.
    Document(String, Option<String>, Value, Value),
    RemoveDocument(String),
    Remove(String),
    /// One of what an agent is made of, in the chat's own store.
    Record(engine::Kind, String, engine::store::Values),
    /// `all`: with what an agent noted and was told.
    RemoveRecord { kind: engine::Kind, name: String, all: bool },
    /// What is written down of the places these agents made to work in.
    Forget(Vec<String>),
}

impl Step {
    pub fn document<D: Document>(name: &str, format: Option<&str>, document: &D) -> Step {
        Step::Document(name.to_string(), format.map(str::to_string), document.to_tree(), document.defaults())
    }

    fn done(&self, store: &dyn Store) -> Result<(), String> {
        match self {
            Step::Write(name, bytes) => store.write_bytes(name, bytes),
            Step::Document(name, format, tree, defaults) => store.write(name, format.as_deref(), tree, defaults),
            Step::RemoveDocument(name) => store.remove(name),
            Step::Remove(name) => store.remove_bytes(name),
            Step::Forget(agents) => crate::sessions::work::environments::forget(store, agents),
            Step::Record(kind, name, values) => store.agents()?.write(*kind, name, values).map_err(|problem| problem.to_string()),
            Step::RemoveRecord { kind, name, all } => {
                let agents = store.agents()?;
                if *all { agents.remove(*kind, name) } else { agents.remove_record(*kind, name) }.map_err(|problem| problem.to_string())
            }
        }
    }
}

/// What a change does, before any of it is done.
#[derive(Default)]
pub struct Plan {
    /// In this order: one that fails part-way leaves the old whole.
    pub steps: Vec<Step>,
    /// What is said when it is done.
    pub said: String,
    /// Why it cannot be kept, though nothing is wrong with the thing itself: what it breaks elsewhere.
    pub refused: Option<String>,
    /// A person's change that waits until they confirm it: what is written meanwhile, and said.
    pub waits: Option<(Step, String)>,
    /// The files it keeps, where one is pressed: `pages/home.md`.
    pub files: Vec<String>,
    /// What a press on what is kept would call.
    pub presses: Vec<Press>,
    /// What an agent could do then and cannot now, a line each.
    pub gains: Vec<String>,
    /// What goes with a thing that is taken away, for the question before it.
    pub goes_too: Option<(Word, String)>,
    /// Why only the person does this, whatever the kind's mark.
    pub is_the_persons: Option<String>,
}

impl Plan {
    /// As the person asked.
    pub fn run(&self, store: &dyn Store) -> Result<String, String> {
        match &self.waits {
            Some((step, said)) => step.done(store).map(|()| said.clone()),
            None => self.keep(store),
        }
    }

    /// At once: what waited was shown and agreed to.
    pub fn keep(&self, store: &dyn Store) -> Result<String, String> {
        if let Some(why) = &self.refused {
            return Err(why.clone());
        }
        self.steps.iter().try_for_each(|step| step.done(store))?;
        Ok(self.said.clone())
    }
}

/// What can be pressed in a thing, and what it calls.
#[derive(Clone, Debug)]
pub struct Press {
    /// The file it stands in: `pages/home.md`.
    pub file: String,
    pub at: At,
    /// The tool it reaches, by whatever way.
    pub tool: String,
    /// What it is given; null where that is not known before.
    pub with: Value,
}

#[derive(Clone, Debug, PartialEq)]
pub enum At {
    Button,
    /// A route of a page, by its name.
    Route(String),
    /// A chord, by its line in the keys file.
    Key(usize, String),
    /// A form, or a value changed in place, of this object. `is_new`: it was not there before.
    Place { object: Option<String>, is_new: bool },
    /// On a component the page shows.
    Shown,
}

const NONE: fn(&dyn Store, &str) -> Vec<String> = |_, _| Vec::new();

/// Every kind.
pub static EVERY: [Kind; 21] = [
    Kind {
        name: "page",
        about: "what goes where on one page of the app",
        kept: "pages/{name}/page.md",
        calls: &[List, Read, Save, Remove],
        see: May::Open,
        change: May::Asks,
        is_pressed: true,
        ships: || ui::ships("page"),
        theirs: |store| ui::theirs(store, "page"),
        list: |store, _| ui::list(store, "page"),
        read: |store, name| ui::read(store, "page", name),
        plan: |store, name, want| ui::plan(store, "page", name, want),
        used_by: |store, name| ui::used_by(store, "page", name),
        is_over: false,
        gives_rights: false,
        set_by: None,
        example: Example { name: "example", text: "An example.\n\n## content\n- label: One\n", key: None, wrong: "An example.\n\n## content\n- marquee: One\n" },
    },
    Kind {
        name: "component",
        about: "how one record looks",
        kept: "components/{name}/component.md",
        calls: &[List, Read, Save, Remove],
        see: May::Open,
        change: May::Asks,
        is_pressed: true,
        ships: || ui::ships("component"),
        theirs: |store| ui::theirs(store, "component"),
        list: |store, _| ui::list(store, "component"),
        read: |store, name| ui::read(store, "component", name),
        plan: |store, name, want| ui::plan(store, "component", name, want),
        used_by: |store, name| ui::used_by(store, "component", name),
        is_over: false,
        gives_rights: false,
        set_by: None,
        example: Example { name: "example-card", text: "One project.\n\n## layout\n- card: {title}\n", key: None, wrong: "One project.\n\n## layout\n- marquee: {title}\n" },
    },
    Kind {
        name: "object",
        about: "what a record holds",
        kept: "objects/{name}/object.md",
        calls: &[List, Read, Save, Remove],
        see: May::Open,
        change: May::Asks,
        is_pressed: true,
        ships: || ui::ships("object"),
        theirs: |store| ui::theirs(store, "object"),
        list: |store, _| ui::list(store, "object"),
        read: |store, name| ui::read(store, "object", name),
        plan: |store, name, want| ui::plan(store, "object", name, want),
        used_by: |store, name| ui::used_by(store, "object", name),
        is_over: false,
        gives_rights: false,
        set_by: None,
        example: Example { name: "examples", text: "Examples.\n\n## data\n- title: text\n", key: None, wrong: "Examples.\n\n## data\n- title: picture\n" },
    },
    Kind {
        name: "element",
        about: "what the app's own code draws, and pages are made of. Write a component of them to have something new",
        kept: "",
        calls: &[List, Read],
        see: May::Open,
        change: May::Person,
        is_pressed: false,
        ships: || ui::ships("element"),
        theirs: |_| Vec::new(),
        list: |store, _| ui::list(store, "element"),
        read: |store, name| ui::read(store, "element", name),
        plan: |_, name, _| Err(format!("{name}: an element is only read")),
        used_by: NONE,
        is_over: false,
        gives_rights: false,
        set_by: None,
        example: Example { name: "", text: "", key: None, wrong: "" },
    },
    Kind {
        name: "pet",
        about: "what lives beside the page",
        kept: "pets/{name}/pet.md",
        calls: &[List, Read, Save, Remove],
        see: May::Open,
        change: May::Asks,
        is_pressed: false,
        ships: || ui::ships("pet"),
        theirs: |store| ui::theirs(store, "pet"),
        list: |store, _| ui::list(store, "pet"),
        read: |store, name| ui::read(store, "pet", name),
        plan: |store, name, want| ui::plan(store, "pet", name, want),
        used_by: |store, name| ui::used_by(store, "pet", name),
        is_over: false,
        gives_rights: false,
        set_by: None,
        example: Example { name: "soot", text: "Soot, a small black cat that is shy and purrs when clicked.\n\n## colours\n- fur: #2B2B33\n- far: #1F1F26\n- mark: #3A3A44\n- pale: #4A4A55\n- outline: #0E0E12\n- eye: #F2C14E\n- pupil: #0E0E12\n- nose: #C98A92\n- light: #FFFFFF\n- heart: #E9546B\n- wear: #3B8E6E\n\n## looks\n- size: 1.2\n- ears: up\n- tail: long\n\n## behaviour\n- body: cat\n- speed: 380\n- when-clicked: purrs\n- left-alone: wash, look, loaf\n\n## hooks\n- take: calm\n- thinking: look-up, until answered\n", key: None, wrong: "A pet.\n\n## no-such-part\n- a: b\n" },
    },
    Kind {
        name: "theme",
        about: "how everything looks; its text is a line for each value, `dark color-accent: #112233`, and saving one sets the lines given over those it has",
        kept: "themes/{name}/theme.md",
        calls: &[List, Read, Save, Set, Remove],
        see: May::Open,
        change: May::Asks,
        is_pressed: false,
        ships: theme::ships,
        theirs: theme::theirs,
        list: |store, _| theme::list(store),
        read: theme::read,
        plan: theme::plan,
        used_by: theme::used_by,
        is_over: true,
        gives_rights: false,
        set_by: None,
        example: Example { name: "Example", text: "dark color-text-accent: #8FD0A0\ndark color-accent: #7FC08F\ndark color-accent-hover: #97CEA4\ndark color-on-accent: #0D1F12\nlight color-text-accent: #2F6A3E\nlight color-accent: #3F7D4E\nlight color-accent-hover: #356B42\nlight color-on-accent: #FFFFFF\n", key: Some(("dark.color-accent", "#445566", "blue-ish")), wrong: "dark no-such-token: 1\n" },
    },
    Kind {
        name: "key",
        about: "what a chord calls, by the chord's name; with no name, the person's keys file whole",
        kept: "keys.md",
        calls: &[List, Read, Save, Remove],
        see: May::Open,
        change: May::Asks,
        is_pressed: true,
        ships: key::ships,
        theirs: key::theirs,
        list: |store, _| Ok(key::list(store)),
        read: key::read,
        plan: key::plan,
        used_by: NONE,
        is_over: false,
        gives_rights: false,
        set_by: None,
        example: Example { name: "cmd-e", text: "- cmd-e: set-preferences\n  - page: home\n", key: None, wrong: "- cmd-e: no-such-tool\n" },
    },
    Kind {
        name: "prompt",
        about: "what the shell in the app's own Linux machine writes before each command; there is one, so it has no name",
        kept: "prompt.md",
        calls: &[List, Read, Save, Remove],
        see: May::Open,
        change: May::Asks,
        is_pressed: false,
        ships: || vec![plain::ONE.to_string()],
        theirs: plain::their_prompt,
        list: |store, _| plain::prompts(store),
        read: |store, _| plain::prompt(store),
        plan: |store, _, want| plain::prompt_plan(store, want),
        used_by: NONE,
        is_over: false,
        gives_rights: false,
        set_by: None,
        example: Example { name: "", text: "Mine.\n\n## prompt\n- folder\n- text: >\n", key: None, wrong: "Mine.\n\n## prompt\n- weather\n" },
    },
    Kind {
        name: "word",
        about: "what the app and its pages say in one language, by the language's code, `en`; `{chat.send}` in a page stands for the word behind that key. The person's own has only the lines they say another way",
        kept: "words/{name}.md",
        calls: &[List, Read, Save, Set, Remove],
        see: May::Open,
        change: May::Asks,
        is_pressed: false,
        ships: words::ships,
        theirs: words::theirs,
        list: |_, _| Ok(words::list()),
        read: words::read,
        plan: words::plan,
        used_by: NONE,
        is_over: false,
        gives_rights: false,
        set_by: None,
        example: Example { name: "en", text: "## chat\n- send: Go\n- reading: It reads {name}\n", key: Some(("chat.reading", "Now reading {name}", "Now reading")), wrong: "## chat\n- sned: Go\n" },
    },
    Kind {
        name: "model",
        about: "who thinks, hears or speaks: a server by its address, or a program by its line, and how much it holds; never its key",
        kept: "models/{name}.md",
        calls: &[List, Read, Save, Set, Remove],
        // (A model's file may be a command line of the person's.)
        see: May::Asks,
        change: May::Person,
        is_pressed: false,
        ships: plain::ships_models,
        theirs: crate::instances::models::names_of_files,
        list: |store, _| Ok(plain::models(store)),
        read: plain::model,
        plan: plain::model_plan,
        used_by: plain::model_used_by,
        is_over: false,
        gives_rights: false,
        set_by: None,
        example: Example {
            name: "example",
            text: "A model.\n\n## endpoint\n- api: chat\n- address: http://127.0.0.1:1/v1\n<!-- the small one -->\n- model: small\n",
            key: Some(("model", "large", "")),
            wrong: "A model.\n\n## endpoint\n- api: pigeon\n",
        },
    },
    Kind {
        name: "preference",
        about: "one choice of the person's: `theme`, `font`, `pet`, `opens`, `voice.speed`, or a value of their own over any theme, `dark.color-accent`",
        kept: "preferences.md",
        calls: &[List, Read, Set],
        see: May::Open,
        change: May::Open,
        is_pressed: false,
        ships: Vec::new,
        theirs: plain::their_preferences,
        list: |store, _| Ok(plain::preferences(store)),
        read: plain::preference,
        // (Set by the tool that checks it: `set_by`.)
        plan: |_, name, _| Err(format!("{name}: a preference is only set")),
        used_by: NONE,
        is_over: false,
        gives_rights: false,
        set_by: Some(plain::set_by),
        example: Example { name: "saving", text: "", key: Some(("", "on", "sometimes")), wrong: "" },
    },
    Kind {
        name: "agent",
        about: "who the person chats with: the tools it has, its skills, and how it works",
        kept: "chat/agents/{name}/agent.md",
        calls: &[List, Read, Save, Set, Remove],
        see: May::Open,
        change: May::Asks,
        is_pressed: false,
        ships: || agents::ships("agent"),
        theirs: |store| agents::theirs(store, "agent"),
        list: |store, _| agents::list(store, "agent"),
        read: |store, name| agents::read(store, "agent", name),
        plan: |store, name, want| agents::plan(store, "agent", name, want),
        used_by: |store, name| agents::used_by(store, "agent", name),
        is_over: false,
        gives_rights: true,
        set_by: None,
        example: Example {
            name: "reader",
            text: "---\ndescription: Reads files and says what is in them.\ntools: files.open\nskills: look-back\n---\nOpen what the person names, and say in two sentences what it holds.\n",
            key: Some(("tools", "files.open, files.edit", "files.fly")),
            wrong: "---\ntools: no-such-tool\n---\nHello.\n",
        },
    },
    Kind {
        name: "role",
        about: "who the super agent gives an item of a quest to; the same lines as an agent",
        kept: "chat/roles/{name}.md",
        calls: &[List, Read, Save, Set, Remove],
        see: May::Open,
        change: May::Asks,
        is_pressed: false,
        ships: || agents::ships("role"),
        theirs: |store| agents::theirs(store, "role"),
        list: |store, _| agents::list(store, "role"),
        read: |store, name| agents::read(store, "role", name),
        plan: |store, name, want| agents::plan(store, "role", name, want),
        used_by: |store, name| agents::used_by(store, "role", name),
        is_over: false,
        gives_rights: true,
        set_by: None,
        example: Example {
            name: "writer",
            text: "---\ndescription: Writes the texts a page needs. Runs nothing.\ntools: files\n---\nWrite what the item asks for, and read it once more before you hand it in.\n",
            key: Some(("tools", "files.open, files.write", "files.fly")),
            wrong: "---\nskills: no-such-skill\n---\nHello.\n",
        },
    },
    Kind {
        name: "skill",
        about: "what an agent opens when it needs it: how a thing is done, and by its line `tools` what does it; it has those its line `skills` names",
        kept: "chat/skills/{name}.md",
        calls: &[List, Read, Save, Set, Remove],
        see: May::Open,
        change: May::Asks,
        is_pressed: false,
        ships: || agents::ships("skill"),
        theirs: |store| agents::theirs(store, "skill"),
        list: |store, _| agents::list(store, "skill"),
        read: |store, name| agents::read(store, "skill", name),
        plan: |store, name, want| agents::plan(store, "skill", name, want),
        used_by: NONE,
        is_over: false,
        gives_rights: true,
        set_by: None,
        example: Example {
            name: "letters",
            text: "---\ndescription: How a letter is written.\n---\n- The first line says what the letter is for.\n- One page at the most.\n",
            key: Some(("description", "How a letter to a friend is written.", "")),
            wrong: "- One page at the most.\n",
        },
    },
    Kind {
        name: "artifact",
        about: "tools, skills and a text that belong together; an agent has them all by its line `artifacts`",
        kept: "chat/artifacts/{name}.md",
        calls: &[List, Read, Save, Set, Remove],
        see: May::Open,
        change: May::Asks,
        is_pressed: false,
        ships: || agents::ships("artifact"),
        theirs: |store| agents::theirs(store, "artifact"),
        list: |store, _| agents::list(store, "artifact"),
        read: |store, name| agents::read(store, "artifact", name),
        plan: |store, name, want| agents::plan(store, "artifact", name, want),
        used_by: NONE,
        is_over: false,
        gives_rights: true,
        set_by: None,
        example: Example {
            name: "desk",
            text: "---\ndescription: Where letters are written.\ntools: files\nskills: write-code\n---\nLetters are in the folder letters.\n",
            key: Some(("tools", "files.open, files.edit", "files.fly")),
            wrong: "---\ntools: files\n---\nIt says not what it is for.\n",
        },
    },
    Kind {
        name: "response",
        about: "the keys of a model's answer, each with what stands behind it",
        kept: "chat/responses/{name}.md",
        calls: &[List, Read, Save, Remove],
        see: May::Open,
        change: May::Asks,
        is_pressed: false,
        ships: || agents::ships("response"),
        theirs: |store| agents::theirs(store, "response"),
        list: |store, _| agents::list(store, "response"),
        read: |store, name| agents::read(store, "response", name),
        plan: |store, name, want| agents::plan(store, "response", name, want),
        used_by: NONE,
        is_over: false,
        gives_rights: true,
        set_by: None,
        example: Example {
            name: "Short",
            text: "- think: why this is next, in a few words\n- act: the calls to make now\n",
            key: None,
            wrong: "---\ncolour: red\n---\n- act: the calls\n",
        },
    },
    Kind {
        name: "cycle",
        about: "the numbers and the sentences of work that goes round. There are two: `request`, from what a person says to the reply, and `mission`, how one is managed. A key left out is as built in",
        kept: "chat/cycles/{name}.md",
        calls: &[List, Read, Save, Set, Remove],
        see: May::Open,
        change: May::Asks,
        is_pressed: false,
        ships: || agents::ships("cycle"),
        theirs: |store| agents::theirs(store, "cycle"),
        list: |store, _| agents::list(store, "cycle"),
        read: |store, name| agents::read(store, "cycle", name),
        plan: |store, name, want| agents::plan(store, "cycle", name, want),
        used_by: NONE,
        is_over: false,
        gives_rights: true,
        set_by: None,
        example: Example {
            name: "request",
            text: "---\nshorten-at: 70\n---\n",
            key: Some(("shorten-at", "60", "500")),
            wrong: "---\nshorten-at: 500\n---\n",
        },
    },
    Kind {
        name: "tool",
        about: "a tool of the person's own: `runs`, a command that finds what the tool takes in its variables, or `server`, what starts an MCP server; an agent has it by its line `tools`, as one of the app's",
        kept: "chat/tools/{name}.md",
        calls: &[List, Read, Save, Set, Remove],
        see: May::Open,
        change: May::Person,
        is_pressed: false,
        ships: Vec::new,
        theirs: |store| agents::theirs(store, "tool"),
        list: |store, _| agents::list(store, "tool"),
        read: |store, name| agents::read(store, "tool", name),
        plan: |store, name, want| agents::plan(store, "tool", name, want),
        used_by: NONE,
        is_over: false,
        gives_rights: true,
        set_by: None,
        example: Example {
            name: "bins",
            text: "---\ndescription: When the bins of a street are emptied.\ntakes: street, kind?: paper | glass\nruns: grep \"$street\" ~/bins.txt | grep \"$kind\"\ndoes: looks\n---\nGive the street as it is written on its sign.\n",
            key: Some(("does", "changes", "maybe")),
            wrong: "---\ndescription: Says nothing of what it runs.\n---\n",
        },
    },
    Kind {
        name: "engine",
        about: "what an instance runs, for work beside the chat: its tools, its phases and its prompt",
        kept: "engines/{name}.md",
        calls: &[List, Read, Save, Remove],
        // (It may hold the command that starts a program of the person's.)
        see: May::Asks,
        change: May::Asks,
        is_pressed: false,
        ships: crate::instances::ships,
        theirs: crate::instances::own_names,
        list: |store, _| Ok(agents::engines(store)),
        read: agents::engine,
        plan: agents::engine_plan,
        used_by: agents::engine_used_by,
        is_over: false,
        gives_rights: true,
        set_by: None,
        example: Example {
            name: "reader",
            text: "Reads the files in its folder.\n\n## tools\n- read\n\n## instructions\nRead what is asked for, and say what it holds.\n",
            key: None,
            wrong: "Reads.\n\n## colours\n- red\n\n## instructions\nRead.\n",
        },
    },
    Kind {
        name: "list",
        about: "something the person keeps, such as films, with one call: what each one holds, as an object says it; the app writes the object, its card and its page",
        kept: "objects/{name}/object.md",
        calls: &[List, Read, Save, Remove],
        see: May::Open,
        change: May::Asks,
        is_pressed: true,
        ships: Vec::new,
        theirs: lists::theirs,
        list: |store, _| Ok(lists::list(store)),
        read: lists::read,
        plan: lists::plan,
        used_by: lists::used_by,
        is_over: false,
        gives_rights: false,
        set_by: None,
        example: Example {
            name: "films",
            text: "Films to see.\n\n## data\n- title: text\n- seen: yes or no\n\n## page\n- order: title\n",
            key: None,
            wrong: "Films to see.\n\n## data\n- title: text\n\n## page\n- group: title\n",
        },
    },
    Kind {
        name: "record",
        about: "what an object holds, by the object's name: `projects/dry`, a line for each value, `title: Boat`",
        kept: "data/{object}.md",
        calls: &[List, Read, Save, Set, Remove],
        see: May::Open,
        change: May::Asks,
        is_pressed: false,
        ships: plain::ships_records,
        theirs: plain::their_records,
        list: plain::records,
        read: plain::record,
        plan: plain::record_plan,
        used_by: NONE,
        is_over: false,
        gives_rights: false,
        set_by: None,
        example: Example { name: "projects/example", text: "about: Two\ntitle: One\n", key: Some(("title", "Three", "")), wrong: "colour: red\n" },
    },
];

/// The calls every kind is reached by, as the tool table names them.
pub const CALLS: [(&str, Does); 5] = [("list", List), ("read", Read), ("save", Save), ("set", Set), ("remove", Remove)];

/// The tools there were for one kind each, and the marks that came in place of theirs. They stay for the
/// files that name them. `true`: it is called by its old name only, and listed nowhere. A mark somebody wrote
/// for one of them says what its kinds' marks here are, and no other: so none stands here for what it never did.
pub const OLD: [(&str, bool, &[&str]); 13] = [
    ("add_command_model", true, &["change model"]),
    ("list_components", false, &["see page", "see component", "see object", "see element"]),
    ("remove_theme", true, &["remove theme"]),
    ("reset_page", true, &[]),
    ("save_data", false, &["change record", "remove record"]),
    ("save_keys", true, &["change key", "remove key"]),
    ("save_model", true, &["change model"]),
    ("save_prompt", true, &["change prompt", "remove prompt"]),
    ("save_theme", true, &["change theme"]),
    ("save_ui", true, &["change page", "change component", "change object", "change pet", "remove page", "remove component", "remove object", "remove pet"]),
    ("set_preferences", false, &["change preference"]),
    ("share_theme", true, &["see theme"]),
    ("share_ui", true, &["see page", "see component", "see object", "see pet"]),
];

/// Whether a tool is there for old files alone.
pub fn is_hidden(tool: &str) -> bool {
    OLD.iter().any(|(old, is_hidden, _)| *old == tool && *is_hidden)
}

/// Those known by their name alone, and the kind each is of: `request#shorten-at`.
const ALONE: [(&str, &str); 2] = [("mission", "cycle"), ("request", "cycle")];

/// The kind called `name`, or that of the one known by this name, or that of the records of the object `name`,
/// each with that name: `Pages` is `page`.
pub fn named(name: &str) -> (&'static Kind, Option<&str>) {
    let name = name.trim();
    if let Some((alone, kind)) = ALONE.iter().find(|(alone, _)| *alone == name) {
        return (named(kind).0, Some(alone));
    }
    let is = |kind: &&Kind| name.eq_ignore_ascii_case(kind.name) || name.eq_ignore_ascii_case(&format!("{}s", kind.name));
    match EVERY.iter().find(is) {
        Some(kind) => (kind, None),
        None => (EVERY.last().expect("the last is the records'"), Some(name)),
    }
}

/// A kind and a name as one kind and its own name for the thing: (`projects`, `dry`) is (record, `projects/dry`).
pub fn one(kind: &str, name: &str) -> (&'static Kind, String) {
    match named(kind) {
        (kind, None) => (kind, name.trim().to_string()),
        (kind, Some(alone)) if name.trim().is_empty() && kind.name != "record" => (kind, alone.to_string()),
        (kind, Some(object)) => (kind, format!("{object}/{}", name.trim())),
    }
}

/// `kind/name#key`, taken apart.
pub fn address(address: &str) -> (&str, &str, Option<&str>) {
    // (`key/cmd-#` ends in the name of a key of the keyboard.)
    let split = address.trim().rsplit_once('#').filter(|(_, key)| !key.trim().is_empty());
    let (thing, key) = split.map_or((address.trim(), None), |(thing, key)| (thing, Some(key.trim())));
    let (kind, name) = thing.split_once('/').unwrap_or((thing, ""));
    (kind, name, key)
}

impl Kind {
    /// How one of it is written, for whoever just asked for its names: the example of its declaration, which a test
    /// takes through its whole life. What a record holds is in its object.
    fn taught(&self, object: Option<&str>) -> String {
        let Example { name, text, key, .. } = self.example;
        let of = if name.is_empty() { self.name.to_string() } else { format!("{}/{name}", self.name) };
        let one = match key {
            Some((key, value, _)) if self.calls.contains(&Does::Set) => format!("\nOne value of it, by its address: {of}{}{key} = {value}", if key.is_empty() { "" } else { "#" }),
            _ => String::new(),
        };
        match object {
            Some(object) if self.name == "record" => format!("\n\nWhat one holds: read object {object}. Its text is a line for each value, `{}`.", text.lines().next().unwrap_or_default()),
            _ if text.is_empty() => one.replacen('\n', "\n\n", 1),
            _ => format!("\n\nHow one is written, {of}:\n{}{one}", text.trim_end()),
        }
    }

    /// Whose the one called `name` is, among `theirs`.
    pub fn whose(&self, theirs: &[String], name: &str) -> Whose {
        match theirs.iter().any(|one| one == name) {
            false => Whose::Shipped,
            true if (self.ships)().iter().any(|one| one == name) => Whose::Changed,
            true => Whose::Yours,
        }
    }

    /// The names of those that ship, are not `listed`, and so were taken away; of records, those of the object.
    pub fn taken_away(&self, listed: &[(String, String)], object: Option<&str>) -> Vec<String> {
        let own = |name: String| match object {
            Some(object) => name.strip_prefix(object)?.strip_prefix('/').map(str::to_string),
            None => Some(name),
        };
        (self.ships)().into_iter().filter_map(own).filter(|name| !listed.iter().any(|(known, _)| known == name)).collect()
    }

    /// Whether what it lists under this name is an object, whose records are its things.
    pub fn is_an_object(&self, name: &str) -> bool {
        self.name == named("").0.name && !name.contains('/')
    }

    /// The change to this one that waits for the person's word: its text, empty where it is to be taken away.
    pub fn waiting(&self, store: &dyn Store, name: &str) -> Option<String> {
        ui::waiting(store, self.name, name).ok()
    }

    /// What it is called in this language; without words of its own there, as it is declared.
    pub fn title(&self, say: &Language) -> &'static str {
        say.of(&format!("kinds.{}", self.name)).unwrap_or(self.name)
    }

    /// What it is, in this language.
    pub fn said(&self, say: &Language) -> &'static str {
        say.of(&format!("kinds.about-{}", self.name)).unwrap_or(self.about)
    }

    fn has(&self, does: Does) -> Result<(), String> {
        if self.calls.contains(&does) {
            return Ok(());
        }
        let has: Vec<&str> = CALLS.iter().filter(|(_, one)| self.calls.contains(one)).map(|(name, _)| *name).collect();
        Err(format!("{}: {}. It has {}.", self.name, self.about, has.join(", ")))
    }

    /// What a change would do, checked.
    pub fn planned(&self, store: &dyn Store, name: &str, want: &Want) -> Result<Plan, String> {
        self.has(match want {
            Want::Text { .. } => Save,
            Want::Value { .. } => Set,
            Want::Gone => Remove,
        })?;
        let mut plan = (self.plan)(store, name, want)?;
        if *want == Want::Gone && plan.is_the_persons.is_none() {
            let used = (self.used_by)(store, name);
            plan.refused = (!used.is_empty()).then(|| used.join("\n"));
        }
        if self.gives_rights && plan.refused.is_none() {
            agents::compared(store, name, &mut plan)?;
        }
        Ok(plan)
    }
}

/// How a list ends that has things of the person's in it.
pub const THEIRS: &str = "The person's own, or changed by them:";

/// What `list` answers: the kinds, or the names of one.
pub fn list(store: &dyn Store, kind: &str) -> Result<String, String> {
    if kind.trim().is_empty() {
        let line = |kind: &Kind| {
            let has: Vec<&str> = CALLS.iter().filter(|(_, does)| kind.calls.contains(does)).map(|(name, _)| *name).collect();
            format!("{}: {} ({})", kind.name, kind.about, has.join(", "))
        };
        let ui = state::ui(store, &mut Vec::new());
        let lines: Vec<String> = EVERY.iter().map(line).collect();
        return Ok(format!("Kinds:\n{}\nObjects whose records you may change: {}.\nOnly read: {}.", lines.join("\n"), plain::kept_objects(&ui).join(", "), plain::READ_ONLY.join(", ")));
    }
    let (kind, object) = named(kind);
    let things = (kind.list)(store, object.unwrap_or_default())?;
    let is_told = things.iter().any(|(_, words)| !words.is_empty());
    let line = |(name, words): (String, String)| if words.is_empty() { name } else { format!("{name}: {words}") };
    let names = match things.is_empty() {
        true => format!("no {} yet", object.unwrap_or(kind.name)),
        false => things.into_iter().map(line).collect::<Vec<_>>().join(if is_told { "\n" } else { ", " }),
    };
    // (Those of an object go by its name alone, as they are listed.)
    let theirs = (kind.theirs)(store).into_iter().filter_map(|name| object.map_or(Some(name.clone()), |object| name.strip_prefix(object)?.strip_prefix('/').map(str::to_string)));
    let theirs = theirs.collect::<Vec<_>>().join(", ");
    let theirs = if theirs.is_empty() { theirs } else { format!("\n{THEIRS} {theirs}") };
    Ok(names + &theirs + &kind.taught(object))
}

/// The kinds in a few words, for an agent that calls them by `app.create` and the others: it has read what each
/// is for. The records go by their object's own name.
pub fn in_short(store: &dyn Store) -> String {
    let names = |fits: fn(&Kind) -> bool| EVERY.iter().filter(|kind| kind.name != named("").0.name && fits(kind)).map(|kind| kind.name).collect::<Vec<_>>().join(", ");
    let ui = state::ui(store, &mut Vec::new());
    format!(
        "Kinds: {}. Only app.set changes: {}. Only read: {}.\nObjects whose records you may change: {}.\nOnly read: {}.",
        names(|kind| kind.calls.contains(&Does::Save)),
        names(|kind| !kind.calls.contains(&Does::Save) && kind.calls.contains(&Does::Set)),
        names(|kind| !kind.calls.contains(&Does::Save) && !kind.calls.contains(&Does::Set)),
        plain::kept_objects(&ui).join(", "),
        plain::READ_ONLY.join(", ")
    )
}

/// What `read` answers: the text, and the names and sizes of the files beside it; or one value of it.
pub fn read(store: &dyn Store, kind: &str, name: &str, key: Option<&str>) -> Result<String, String> {
    let (kind, name) = one(kind, name);
    // One of a kind may be pointed at by its key alone: `preference#font`.
    let (name, key) = if name.is_empty() { (key.unwrap_or_default().to_string(), None) } else { (name, key) };
    let thing = (kind.read)(store, &name)?;
    if let Some(key) = key {
        let known = |values: &Vec<(String, String)>| values.iter().find(|(name, _)| name == key).map(|(_, value)| value.clone());
        return thing.values.as_ref().map_or_else(|| value_of(&thing.text, key), known).ok_or_else(|| format!("{name}: it has no value `{key}` of its own"));
    }
    if thing.files.is_empty() {
        return Ok(if thing.text.is_empty() { thing.note } else { thing.text });
    }
    let files: Vec<String> = thing.files.iter().map(|(file, bytes)| format!("{file}, {} bytes", bytes.len())).collect();
    Ok(format!("{}\n({}: {})", thing.text, if files.len() == 1 { "Beside it" } else { "Beside them" }, files.join("; ")))
}

/// One, whole, as `save` takes it: with the bytes of the files beside it, in base64.
pub fn shared(store: &dyn Store, kind: &str, name: &str) -> Result<String, String> {
    let (known, own) = one(kind, name);
    let thing = (known.read)(store, &own)?;
    let files: BTreeMap<String, String> = thing.files.into_iter().map(|(file, bytes)| (file, base64::engine::general_purpose::STANDARD.encode(bytes))).collect();
    let mut shared = json!({ "kind": kind, "name": name, "text": thing.text });
    if !files.is_empty() {
        shared["files"] = json!(files);
    }
    serde_json::to_string_pretty(&shared).map_err(|problem| problem.to_string())
}

/// The value behind `key` in a text of `name: value` lines: `dark.color-accent` stands there as `dark color-accent`.
fn value_of(text: &str, key: &str) -> Option<String> {
    let is = |name: &str| name.trim() == key || name.trim().replacen(' ', ".", 1) == key;
    text.lines().filter_map(|line| line.trim_start().trim_start_matches("- ").split_once(':')).find(|(name, _)| is(name)).map(|(_, value)| dry_core::off_a_line(value.trim()))
}

// ── A call, as what it asks of a kind ────────────────────────────────────

/// A change asked for, by whichever name.
pub struct Asked {
    pub kind: &'static Kind,
    pub name: String,
    pub want: Want,
}

impl Asked {
    pub fn planned(&self, store: &dyn Store) -> Result<Plan, String> {
        self.kind.planned(store, &self.name, &self.want)
    }
}

/// The change this call asks for; none for a call that changes no thing of a kind. `Err`: it is one, and
/// cannot be read.
pub fn asked(store: &dyn Store, tool: &str, with: &Value) -> Result<Option<Asked>, String> {
    let text = |name: &str| with[name].as_str().unwrap_or_default();
    let of = |kind: &str, name: &str, want: Want| {
        let (kind, name) = one(kind, name);
        Ok(Some(Asked { kind, name, want }))
    };
    match tool {
        "save" => {
            if text("text").trim().is_empty() && !named(text("kind")).0.is_over {
                return Err("give its text; remove takes one away".to_string());
            }
            of(text("kind"), text("name"), Want::Text { text: text("text").to_string(), files: files(&with["files"]), format: None })
        }
        "set" => {
            let (kind, name, key) = address(text("address"));
            let key = key.ok_or_else(|| format!("{}: say which value, after a `#`: theme/Sea#dark.color-accent", text("address")))?;
            of(kind, name, Want::Value { key: key.to_string(), value: with["value"].as_str().map(str::to_string) })
        }
        "remove" => of(text("kind"), text("name"), Want::Gone),
        "save_ui" => {
            folder_of(text("kind"))?;
            of(text("kind"), text("name"), Want::text(text("text")))
        }
        "confirm_ui" => of(text("kind"), text("name"), Want::text(&ui::waiting(store, text("kind"), text("name"))?)),
        "reset_page" => {
            crate::pages::has_a_shipped_one(text("page"))?;
            of("page", text("page"), Want::Gone)
        }
        "save_theme" => {
            let lines = theme::lines(&with["values"])?;
            of("theme", text("name"), Want::Text { text: lines, files: files(&with["pictures"]), format: with["format"].as_str().map(str::to_string) })
        }
        "remove_theme" => of("theme", text("theme"), Want::Gone),
        "save_keys" => of("key", "", whole(text("text"))),
        "save_prompt" => of("prompt", "", whole(text("text"))),
        "save_model" => of("model", text("name"), Want::text(text("text"))),
        "add_command_model" => of("model", text("name").trim(), Want::text(&crate::instances::models::command_file(text("command")))),
        "save_data" => {
            let ui = state::ui(store, &mut Vec::new());
            // (One of the app's own places stands for another tool: `live::save`.)
            if ui.place(text("place")).is_ok_and(|place| place.live) {
                return Ok(None);
            }
            let want = match with["values"].as_object() {
                Some(values) => Want::text(&values.iter().map(|(name, words)| format!("{name}: {}\n", dry_core::on_a_line(words.as_str().unwrap_or_default()))).collect::<String>()),
                None if text("id").is_empty() => return Err("say which record to remove, or what a new one says".to_string()),
                None => Want::Gone,
            };
            Ok(Some(Asked { kind: named("record").0, name: format!("{}/{}", text("place"), text("id")), want }))
        }
        _ => Ok(None),
    }
}

/// A file kept whole; empty, it is taken away.
fn whole(text: &str) -> Want {
    if text.trim().is_empty() { Want::Gone } else { Want::text(text) }
}

fn files(given: &Value) -> BTreeMap<String, String> {
    given.as_object().into_iter().flatten().map(|(file, bytes)| (file.clone(), bytes.as_str().unwrap_or_default().to_string())).collect()
}

/// The call that is meant: a preference is set by the tool that checks it, and by its mark.
pub fn meant(tool: &str, with: Value) -> Result<(String, Value), String> {
    if tool != "set" {
        return Ok((tool.to_string(), with));
    }
    let (kind, name, key) = address(with["address"].as_str().unwrap_or_default());
    let Some(set_by) = named(kind).0.set_by else { return Ok((tool.to_string(), with)) };
    let name = if name.is_empty() { key.unwrap_or_default() } else { name };
    set_by(name, with["value"].as_str()).map(|(tool, with)| (tool.to_string(), with))
}

/// Why this call cannot be made at all: the kind it is for has no such call.
pub fn lacks(tool: &str, with: &Value) -> Result<(), String> {
    let Some((_, does)) = CALLS.iter().find(|(name, _)| *name == tool) else { return Ok(()) };
    let kind = with["kind"].as_str().or_else(|| with["address"].as_str().map(|one| address(one).0)).unwrap_or_default();
    if kind.is_empty() { Ok(()) } else { named(kind).0.has(*does) }
}

/// Whether a tool changes things of a kind, by whichever name it has.
pub fn changes(tool: &str) -> bool {
    let is_generic = CALLS.iter().any(|(name, does)| *name == tool && ![List, Read].contains(does));
    is_generic || ["confirm_ui", "discard_ui", "reset_page"].contains(&tool) || OLD.iter().any(|(old, _, marks)| *old == tool && marks.iter().any(|mark| !mark.starts_with("see ")))
}

/// Whether what this call keeps is pressed later, and calls tools then.
pub fn keeps_what_is_pressed(tool: &str, with: &Value) -> bool {
    let is = |mark: &String| mark.strip_prefix("change ").is_some_and(|kind| EVERY.iter().any(|one| one.name == kind && one.is_pressed));
    !["remove", "discard_ui"].contains(&tool) && marks_of(tool, with).is_none_or(|marks| marks.iter().any(is))
}

/// Whether this call changes what an agent is made of. One that leaves the kind open may.
pub fn gives_rights(tool: &str, with: &Value) -> bool {
    let is = |mark: &String| mark.split_once(' ').is_some_and(|(_, kind)| EVERY.iter().any(|one| one.name == kind && one.gives_rights));
    changes(tool) && marks_of(tool, with).is_none_or(|marks| marks.iter().any(is))
}

/// The marks a call is judged by, the strictest of them; none of these, by the tool's own. `None`: the call
/// leaves open which kind it is of, so it may be the person's.
pub fn marks_of(tool: &str, with: &Value) -> Option<Vec<String>> {
    let text = |name: &str| with[name].as_str();
    let kind = |name: Option<&str>| {
        let name = name.map(str::trim).filter(|name| dry_core::ui::outline::is_name(&name.to_lowercase()))?;
        Some(named(name).0.name)
    };
    // (Who may not change a page changes none by a list.)
    let made_of = |kind: &str| if kind == "list" { &lists::MADE_OF[..] } else { &[] };
    let of = |verb: &str, kind: &str| Some([kind].iter().chain(made_of(kind)).map(|kind| format!("{verb} {kind}")).collect());
    match tool {
        // (Which kinds there are is no secret.)
        "list" if with["kind"].is_null() || text("kind").is_some_and(|kind| kind.trim().is_empty()) => Some(Vec::new()),
        "list" => of("see", kind(text("kind"))?),
        "read" => of("see", kind(text("address").map(|one| address(one).0))?),
        "set" => match kind(text("address").map(|one| address(one).0))? {
            // (Set by a tool with a mark of its own; which one is open while the address is.)
            one if named(one).0.set_by.is_some() => meant(tool, with.clone()).ok().and_then(|(tool, with)| marks_of(&tool, &with)),
            // A value taken away is a change, and a loss: by none given, or by a text of nothing.
            one if text("value").is_none_or(|value| value.trim().is_empty() || is_a_hole(value)) => Some(vec![format!("change {one}"), format!("remove {one}")]),
            one => of("change", one),
        },
        "save" => of("change", kind(text("kind"))?),
        // A page of the app's own is put back, never taken away: that has a tool of its own, and its mark.
        "remove" => match kind(text("kind"))? {
            "page" if text("name").is_none_or(|name| is_a_hole(name) || crate::pages::shipped(name.trim()).is_some()) => Some(vec!["reset_page".to_string()]),
            one => of("remove", one),
        },
        "save_ui" => {
            let kind = kind(text("kind"))?;
            Some(of_old(tool, with).into_iter().filter(|mark| mark.ends_with(&format!(" {kind}"))).collect()).filter(|marks: &Vec<String>| !marks.is_empty())
        }
        "share_ui" => of("see", kind(text("kind"))?),
        // These two have marks of their own beside. (What is kept may be that it goes.)
        "confirm_ui" => kind(text("kind")).map(|kind| vec![tool.to_string(), format!("change {kind}"), format!("remove {kind}")]),
        "discard_ui" => kind(text("kind")).map(|kind| vec![tool.to_string(), format!("change {kind}")]),
        _ => Some(of_old(tool, with)).filter(|marks| !marks.is_empty()).or_else(|| Some(vec![tool.to_string()])),
    }
}

/// The marks an old tool's call is judged by: of one that may take a thing away, by a text of nothing, that too
/// unless it is given one.
fn of_old(tool: &str, with: &Value) -> Vec<String> {
    let has = |name: &str| with[name].as_str().is_some_and(|text| !text.trim().is_empty() && !is_a_hole(text));
    let only_changes = if tool == "save_data" { with["values"].is_object() } else { has("text") };
    let marks = OLD.iter().find(|(old, ..)| *old == tool).map_or(&[][..], |(_, _, marks)| marks);
    let is_meant = |mark: &&&str| !only_changes || !mark.starts_with("remove ");
    marks.iter().filter(is_meant).map(|mark| mark.to_string()).collect()
}

/// A place in a file that is filled in by what is typed or by a record: `{name}`.
fn is_a_hole(text: &str) -> bool {
    text.trim().starts_with('{') && text.trim().ends_with('}')
}
