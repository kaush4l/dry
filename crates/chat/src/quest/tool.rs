//! tool.rs: the artifact `quest`: the record of one quest, to be read. Who writes what came of it has this
//! and nothing else. It changes nothing, and answers no question of the person's.

use std::sync::Arc;

use engine::Store;
use engine::tool::{Artifact, Made, Part, Tool, at_once};

use super::depth::Record;

/// Its name, as a role's file has it.
pub const QUEST: &str = "quest";

/// The artifact, for the quest of whoever has it; without one it says that there is none.
pub fn artifact(of: Option<(Arc<dyn Store>, String)>) -> Artifact {
    let read = move || {
        let (store, name) = of.as_ref().ok_or("there is no quest here")?;
        Record::read(store, name).map_err(|problem| problem.to_string())
    };
    let every = read.clone();
    let tool = |name: &str, description: &str, args: &[&str], call| Part::Tool(Tool { name: name.into(), description: description.into(), args: args.iter().map(|arg| arg.to_string()).collect(), call });
    let parts = vec![
        tool("list", "What the person asked for, and each item with how it stands.", &[], at_once(move |_| every().map(|record| record.list()))),
        tool("item", "All that is kept of one item, by its number: item(1.2).", &["item"], at_once(move |item| {
            let record = read()?;
            let name = item.trim().trim_matches(['[', ']']);
            record.brief(name).ok_or_else(|| format!("{name:?} is no item: {}", record.names().join(", ")))
        })),
    ];
    Artifact { name: QUEST.into(), description: "The record of the quest: what was asked, done, seen and decided. It is only read.".into(), parts, context: None }
}

/// The artifact by its name, for whoever asks what a role can call.
pub fn made() -> Made {
    Made { name: QUEST.into(), make: Arc::new(|_| artifact(None).into()) }
}
