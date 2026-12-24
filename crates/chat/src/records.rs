//! records.rs: what an agent is made of, as the app's list of kinds (`kinds.rs` there) sees it: each a
//! file of lines between `---`, and a text under them. What the files say is in the engine crate, by type;
//! here is only what one is checked by before it is kept.

use std::sync::{Arc, Mutex};

use engine::read::typed;
use engine::store::{Values, Written, cleaned};
use engine::tool::{Artifact, Part, Tool, at_once};
use engine::{ArtifactSpec, EngineSpec, Error, Kind, Markdown, Phase, Record, ResponseSpec, Skill, Store, Toolbox};

use crate::machine::Machine;
use crate::quest::cycle::Watching;
use crate::quest::shape::{self, Once, RoundByRound, SideBySide};
use crate::{Desk, Themes, agents, checked, kept, roles};

/// One kind of record.
pub struct Table {
    /// One of them: `skill`.
    pub name: &'static str,
    pub kind: Kind,
    check: fn(&Arc<dyn Store>, &str, &Written) -> Result<(), Error>,
}

pub static EVERY: [Table; 8] = [
    Table { name: "agent", kind: EngineSpec::KIND, check: |store, name, written| works(&agents::changed_to(store, name, written)?) },
    Table { name: "role", kind: roles::KIND, check: |store, name, written| works(&roles::typed_role(store, name, written)?) },
    Table { name: "skill", kind: Skill::KIND, check: |store, name, written| typed::<Skill>(store.as_ref(), name, written).map(drop) },
    Table { name: "artifact", kind: ArtifactSpec::KIND, check: artifact },
    Table { name: "phase", kind: Phase::KIND, check: |store, name, written| typed::<Phase>(store.as_ref(), name, written).map(drop) },
    Table { name: "response", kind: ResponseSpec::KIND, check: |store, name, written| typed::<ResponseSpec>(store.as_ref(), name, written).map(drop) },
    Table { name: "cycle", kind: engine::cycle::KIND, check: cycle },
    Table { name: "shape", kind: shape::KIND, check: shape },
];

pub fn table(name: &str) -> Option<&'static Table> {
    EVERY.iter().find(|table| table.name == name)
}

impl Table {
    /// The names of those that ship.
    pub fn ships(&self) -> Vec<String> {
        let name = |path: &str| path.strip_prefix(self.kind.name)?.strip_prefix('/')?.split(['/', '.']).next().map(str::to_string);
        kept::SHIPPED.iter().filter_map(|(path, _)| name(path)).collect()
    }

    /// The text of one, as its file has it.
    pub fn text(&self, values: &Values) -> String {
        Markdown::text(self.kind, values)
    }

    /// A text as the values it keeps, if one of this name can be kept so.
    pub fn read(&self, store: &Arc<dyn Store>, name: &str, text: &str) -> Result<Values, Error> {
        self.checked(store, name, Markdown::read(self.kind, checked(name)?, text)?)
    }

    /// The values of one, if it can be kept so.
    pub fn checked(&self, store: &Arc<dyn Store>, name: &str, written: Written) -> Result<Values, Error> {
        checked(name)?;
        (self.check)(store, name, &written)?;
        cleaned(self.kind, name, &written.values())
    }

    /// The values with this one changed; with none, without it.
    pub fn set(&self, store: &Arc<dyn Store>, name: &str, now: Written, key: &str, value: &str) -> Result<Values, Error> {
        let changed = now.with(key, value.trim());
        // (A folder that somebody chose is not looked at for another.)
        let changed = if key == "folder" { changed.with("new_folder", "") } else { changed };
        self.checked(store, name, changed)
    }
}

/// Whether an agent of these lines could work: its machine is one, and each tool it names is there.
fn works(spec: &EngineSpec) -> Result<(), Error> {
    if let Some(place) = &spec.place {
        Machine::named(place).map_err(|problem| Error::file(&spec.name, problem))?;
    }
    spec.parts(&every_tool()).map(drop)
}

fn artifact(store: &Arc<dyn Store>, name: &str, written: &Written) -> Result<(), Error> {
    let tools = typed::<ArtifactSpec>(store.as_ref(), name, written)?.tools;
    let with_them = Written { place: name.to_string(), keys: Vec::new() }.with("tools", &tools.join(", ")).with("instructions", name);
    works(&typed(store.as_ref(), name, &with_them)?)
}

/// There are two, and which they are is code.
fn cycle(store: &Arc<dyn Store>, name: &str, written: &Written) -> Result<(), Error> {
    use engine::cycle::{Cycle, Request, checked};
    match name {
        Request::NAME => checked::<Request>(store.as_ref(), written).map(drop),
        Watching::NAME => checked::<Watching>(store.as_ref(), written).map(drop),
        _ => Err(Error::file(name, format!("there are two cycles, {} and {}", Request::NAME, Watching::NAME))),
    }
}

/// There are three, and which one an item has is code.
fn shape(store: &Arc<dyn Store>, name: &str, written: &Written) -> Result<(), Error> {
    use engine::cycle::{Cycle, checked};
    match name {
        Once::NAME => checked::<Once>(store.as_ref(), written).map(drop),
        RoundByRound::NAME => checked::<RoundByRound>(store.as_ref(), written).map(drop),
        SideBySide::NAME => checked::<SideBySide>(store.as_ref(), written).map(drop),
        _ => Err(Error::file(name, format!("there are three shapes, {}, {} and {}", Once::NAME, RoundByRound::NAME, SideBySide::NAME))),
    }
}

/// Every tool an agent may have, and none that does anything: what its file names is held to it. Those that a
/// request brings along stand here by their names alone.
pub(crate) fn every_tool() -> Toolbox {
    const BROUGHT: [(&str, &[&str]); 3] = [("memory", &["add", "remove"]), ("team", &["make", "ask", "list", "end"]), ("job", &["start"])];
    let mut toolbox = crate::toolbox(Arc::new(Mutex::new(Themes::of(Vec::new()))), &Desk::closed());
    let call = |name: &&str| Part::Tool(Tool { name: name.to_string(), description: String::new(), args: Vec::new(), call: at_once(|_| Err("it is only named here".to_string())) });
    toolbox.parts.extend(BROUGHT.map(|(name, calls)| Artifact { name: name.into(), description: String::new(), parts: calls.iter().map(call).collect(), context: None }.into()));
    toolbox
}

/// What goes when one is removed: itself, or with an agent every agent it made. One that ships stays, as it
/// ships, and an agent's chat and memory with it.
pub fn gone(store: &Arc<dyn Store>, table: &Table, name: &str) -> Result<Vec<String>, Error> {
    let is_an_agent = table.kind == EngineSpec::KIND && store.shipped(table.kind, checked(name)?)?.is_none();
    Ok(if is_an_agent { agents::with_team(store, name).into_iter().rev().collect() } else { vec![name.to_string()] })
}
