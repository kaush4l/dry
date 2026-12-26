//! store/sqlite/copy.rs: how a page's copy of the computer's agents takes in what the computer tells (`board.rs`).
//!
//! The copy is one version of the computer's, and on top of it what this page changed since. Of a chat that goes on
//! the computer tells only what was added since that version, and this page's own messages are among it. So they are
//! taken off first, and only those that the computer has not yet are put back, after what was said there meanwhile:
//!
//! ```text
//!   the version │ mine            is told  │ theirs, mine      ─►   the version │ theirs, mine
//! ```

use std::collections::BTreeMap;

use rusqlite::{Connection, params};

use super::{Change, columns, quoted};
use crate::store::told::{self, Agent, Numbered, Told};

/// For each agent that this page changed since the copy's version: how many messages of it are that version's. None
/// where more than messages was changed: what is that version's is gone then.
#[derive(Debug, Default, PartialEq)]
pub struct Own(BTreeMap<String, Option<usize>>);

impl Own {
    /// The copy is a version of the computer's now, and these changes on top.
    pub fn of<'a>(copy: &Connection, new: impl IntoIterator<Item = &'a Numbered>) -> rusqlite::Result<Own> {
        let mut added: BTreeMap<String, Option<usize>> = BTreeMap::new();
        for Numbered { change, .. } in new {
            let count = added.entry(change.agent().to_string()).or_insert(Some(0));
            *count = count.zip(messages_in(change)).map(|(before, more)| before + more);
        }
        let mut own = BTreeMap::new();
        for (name, added) in added {
            let there = count(copy, &name)?;
            own.insert(name, added.map(|added| there.saturating_sub(added)));
        }
        Ok(Own(own))
    }

    /// This page made one more change, which is in the copy already.
    pub fn made(&mut self, copy: &Connection, change: &Change) -> rusqlite::Result<()> {
        let is_known = self.0.contains_key(change.agent());
        let begins = match messages_in(change) {
            Some(_) if is_known => return Ok(()),
            Some(added) => Some(count(copy, change.agent())?.saturating_sub(added)),
            None => None,
        };
        self.0.insert(change.agent().to_string(), begins);
        Ok(())
    }

    /// Takes in what is told, and puts this page's changes that are not in it on top. `false`: that cannot be done
    /// from what was added alone, nothing was changed, and all is to be asked for.
    pub fn takes<'a>(&self, copy: &Connection, told: &Told, new: impl IntoIterator<Item = &'a Numbered> + Clone) -> rusqlite::Result<bool> {
        if told.agents.iter().any(|(name, agent)| agent.is_added && self.0.get(name) == Some(&None)) {
            return Ok(false);
        }
        let gone = |name: String| (name, Agent::default());
        // (All there are: whoever this page knows besides is gone.)
        let mut agents: BTreeMap<String, Agent> = if told.is_all { everyone(copy)?.into_iter().map(gone).collect() } else { BTreeMap::new() };
        agents.extend(told.agents.clone());
        let whole = copy.unchecked_transaction()?;
        for (name, agent) in &agents {
            match (agent.is_added, self.0.get(name).copied().flatten()) {
                (true, Some(begins)) => {
                    let first = "SELECT id FROM messages WHERE agent = ?1 ORDER BY id LIMIT ?2";
                    whole.execute(&format!("DELETE FROM messages WHERE agent = ?1 AND id NOT IN ({first})"), params![name, begins as i64])?;
                }
                (true, None) => {}
                (false, _) => Change::Remove { table: told::KIND.name.to_string(), name: name.clone(), all: true }.make_in(&whole)?,
            }
            let own = new.clone().into_iter().map(|one| &one.change).filter(|change| change.agent() == name);
            agent.changes.iter().chain(own).try_for_each(|change| change.make_in(&whole))?;
        }
        whole.commit()?;
        Ok(true)
    }
}

/// How many messages it adds; none for a change that does anything else.
fn messages_in(change: &Change) -> Option<usize> {
    match change {
        Change::Append { messages, .. } => Some(messages.len()),
        _ => None,
    }
}

fn count(copy: &Connection, agent: &str) -> rusqlite::Result<usize> {
    copy.query_row("SELECT count(*) FROM messages WHERE agent = ?1", [agent], |row| row.get::<_, i64>(0)).map(|count| count as usize)
}

/// Whoever the copy has anything of.
fn everyone(copy: &Connection) -> rusqlite::Result<Vec<String>> {
    let agents = if columns(copy, told::KIND.name)?.is_empty() { String::new() } else { format!(" UNION SELECT name FROM {}", quoted(told::KIND.name)) };
    let mut asked = copy.prepare(&format!("SELECT agent FROM notes UNION SELECT agent FROM messages{agents}"))?;
    asked.query_map([], |row| row.get(0))?.collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{Message, Role};
    use crate::store::sqlite::OWN_TABLES;

    fn say(n: u64, words: &str) -> Numbered {
        let message = Message { role: Role::Person, words: words.into(), at: String::new() };
        Numbered { n, change: Change::Append { agent: "chat".into(), messages: vec![message] }, seen: String::new() }
    }

    fn told(is_added: bool, words: &[&str]) -> Told {
        let changes = words.iter().map(|words| say(0, words).change).collect();
        Told { agents: [("chat".to_string(), Agent { is_added, changes })].into(), ..Told::default() }
    }

    fn copy(words: &[&str]) -> Connection {
        let copy = Connection::open_in_memory().unwrap();
        copy.execute_batch(OWN_TABLES).unwrap();
        words.iter().for_each(|words| say(0, words).change.make_in(&copy).unwrap());
        copy
    }

    fn words(copy: &Connection) -> Vec<String> {
        copy.prepare("SELECT words FROM messages ORDER BY id").unwrap().query_map([], |row| row.get(0)).unwrap().map(Result::unwrap).collect()
    }

    fn does(copy: &Connection, own: &mut Own, one: &Numbered) {
        one.change.make_in(copy).unwrap();
        own.made(copy, &one.change).unwrap();
    }

    #[test]
    fn a_message_of_this_page_that_is_told_back_to_it_is_there_once() {
        let (copy, mut own) = (copy(&["old"]), Own::default());
        does(&copy, &mut own, &say(1, "mine"));
        // The computer kept it, and another device had said something first.
        assert!(own.takes(&copy, &told(true, &["theirs", "mine"]), &[]).unwrap());
        assert_eq!(words(&copy), ["old", "theirs", "mine"]);
        // From there on, only what is new is added.
        let own = Own::of(&copy, &[]).unwrap();
        assert!(own.takes(&copy, &told(true, &["more"]), &[]).unwrap());
        assert_eq!(words(&copy), ["old", "theirs", "mine", "more"]);
    }

    #[test]
    fn what_the_computer_has_not_yet_stays_after_what_was_said_there() {
        let (copy, mut own) = (copy(&["old"]), Own::default());
        let (first, second) = (say(1, "first"), say(2, "second"));
        does(&copy, &mut own, &first);
        does(&copy, &mut own, &second);
        let new = [second];
        assert!(own.takes(&copy, &told(true, &["theirs", "first"]), &new).unwrap());
        assert_eq!(words(&copy), ["old", "theirs", "first", "second"]);
        let own = Own::of(&copy, &new).unwrap();
        assert_eq!(own, Own([("chat".to_string(), Some(3))].into()));
        assert!(own.takes(&copy, &told(true, &["second"]), &[]).unwrap());
        assert_eq!(words(&copy), ["old", "theirs", "first", "second"]);
    }

    #[test]
    fn a_chat_that_this_page_cleared_is_asked_for_whole() {
        let (copy, mut own) = (copy(&["old"]), Own::default());
        does(&copy, &mut own, &Numbered { n: 1, change: Change::Clear { agent: "chat".into() }, seen: String::new() });
        does(&copy, &mut own, &say(2, "anew"));
        assert!(!own.takes(&copy, &told(true, &["theirs"]), &[]).unwrap());
        assert_eq!(words(&copy), ["anew"]);
        let whole = Told { is_all: true, ..told(false, &["old", "theirs"]) };
        assert!(own.takes(&copy, &whole, &[say(2, "anew")]).unwrap());
        assert_eq!(words(&copy), ["old", "theirs", "anew"]);
    }
}
