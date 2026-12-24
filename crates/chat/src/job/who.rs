//! who.rs: a sub-agent for one quest: a role that is there, told something more, with some of its calls taken
//! away. The super agent writes it with the list of items; it can be given no call that the role has not,
//! and is gone with its quest.
//!
//! ```text
//!   who: form tester ─ is: tester ─ told: an order is a file ─ without: terminal
//!           │              │ its rules, its calls                 │ less of them
//!           └──────────────┴──► one who can do no more than a tester, and is told one thing more
//! ```

use engine::tool::means;
use serde::{Deserialize, Serialize};

use super::{Item, Job};
use crate::roles::{Role, SUMMARY, SUPER_AGENT};

/// Calls by which something is seen for oneself.
const SEE: [&str; 3] = ["terminal", "preview", "screen"];

/// A role narrowed, for one quest alone.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SubAgent {
    pub name: String,
    /// The role it is made from.
    pub is: String,
    /// What it is told beside the task, after its role's own rules.
    #[serde(default)]
    pub told: String,
    /// The calls of the role that it has not.
    #[serde(default)]
    pub without: Vec<String>,
}

/// The sub-agent of this name, if it is one.
pub fn sub_agent<'a>(who: &'a [SubAgent], name: &str) -> Option<&'a SubAgent> {
    who.iter().find(|one| one.name == name)
}

/// The role beneath this name: of a sub-agent the one it is made from, else itself.
fn beneath<'a>(who: &'a [SubAgent], name: &'a str) -> &'a str {
    sub_agent(who, name).map_or(name, |one| &one.is)
}

impl Job {
    pub fn role_beneath<'a>(&'a self, name: &'a str) -> &'a str {
        beneath(&self.who, name)
    }

    /// The role whoever is called so works in, and the calls that are taken from it.
    pub fn works_as<'a>(&'a self, name: &'a str, without: &[String]) -> (&'a str, Vec<String>) {
        let less = sub_agent(&self.who, name).map_or(&[][..], |one| &one.without);
        (self.role_beneath(name), [less, without].concat())
    }

    /// Who tries this item: the one picked for it, `tester`, or another that sees for itself. Never of the
    /// role that made it.
    pub fn tester(&self, item: &Item, roles: &[Role]) -> Option<String> {
        let made_by = self.role_beneath(&item.role);
        let fits = |name: &str| can_try(&self.who, name, made_by, roles).is_ok();
        let picked = item.tried_by.iter().map(String::as_str);
        let others = std::iter::once("tester").chain(roles.iter().map(|role| role.name.as_str()));
        picked.chain(others).find(|name| fits(name)).map(str::to_string)
    }
}

/// Whether these sub-agents, and who each item names, can do what they are given. Whatever cannot be is said with its
/// reason, for whoever wrote the list to put right.
pub fn can_be_done(items: &[Item], who: &[SubAgent], roles: &[Role]) -> Result<(), String> {
    who.iter().enumerate().try_for_each(|(at, one)| can_be(one, &who[..at], roles))?;
    items.iter().enumerate().try_for_each(|(at, item)| {
        given(who, &item.role, &item.without, roles)?;
        let made_by = beneath(who, &item.role);
        item.tried_by.as_ref().map_or(Ok(()), |by| can_try(who, by, made_by, roles)).map_err(|why| format!("item {}: {why}", at + 1))
    })
}

/// Whether each sub-agent was given something: one that nothing goes to is a line forgotten under an item.
pub(super) fn each_has_work(items: &[Item], who: &[SubAgent]) -> Result<(), String> {
    let has = |one: &&SubAgent| !items.iter().any(|item| item.role == one.name || item.tried_by.as_ref() == Some(&one.name));
    who.iter().find(has).map_or(Ok(()), |one| Err(format!("who: {}: no item is by it or tried by it: write its name there, or leave it out", one.name)))
}

fn can_be(one: &SubAgent, before: &[SubAgent], roles: &[Role]) -> Result<(), String> {
    let refused = |why: String| Err(format!("who: {}: {why}", one.name));
    if one.is.trim().is_empty() {
        return refused(format!("write under it the role it is made from, `- is: …`, one of {}", names(roles)));
    }
    if [SUPER_AGENT, SUMMARY].contains(&one.name.as_str()) || roles.iter().any(|role| role.name == one.name) {
        return refused("a role is called so already: give it a name of its own".to_string());
    }
    if sub_agent(before, &one.name).is_some() {
        return refused("two are called so".to_string());
    }
    match roles.iter().find(|role| role.name == one.is) {
        None => refused(format!("is: {:?} is no role here, and it can only be made from one: {}", one.is, names(roles))),
        Some(role) => role.can_work_without(&one.without).or_else(|why| refused(why)),
    }
}

/// The role of this name, with what is taken from it: a role, or a sub-agent made from one.
fn given<'a>(who: &[SubAgent], name: &str, without: &[String], roles: &'a [Role]) -> Result<&'a Role, String> {
    let is = beneath(who, name);
    let role = roles.iter().find(|role| role.name == is).ok_or_else(|| {
        let made: Vec<&str> = who.iter().map(|one| one.name.as_str()).collect();
        format!("nobody here is called {name:?}: there are {}{}", names(roles), made.iter().map(|name| format!(", {name}")).collect::<String>())
    })?;
    role.can_work_without(without)?;
    Ok(role)
}

/// Whether this one can try what `made_by` made: it is of another role, whatever it is called, and with what is left to
/// it it can see for itself.
fn can_try(who: &[SubAgent], name: &str, made_by: &str, roles: &[Role]) -> Result<(), String> {
    let role = given(who, name, &[], roles)?;
    if role.name == made_by {
        return Err(format!("tried by: {name} is a {made_by}, as who makes it: another role tries it"));
    }
    let gone = sub_agent(who, name).map_or(&[][..], |one| &one.without);
    let sees = role.calls.iter().filter(|call| !gone.iter().any(|gone| means(gone, call))).any(|call| SEE.iter().any(|see| means(see, call)));
    if sees { Ok(()) } else { Err(format!("tried by: {name} could see nothing of it: who tries needs one of {}", SEE.join(", "))) }
}

fn names(roles: &[Role]) -> String {
    roles.iter().map(|role| role.name.as_str()).collect::<Vec<_>>().join(", ")
}
