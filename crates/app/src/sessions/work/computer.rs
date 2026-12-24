//! computer.rs: agents work on this computer itself, each in its own folder (`crate::computer`).
//!
//! A file is held to that folder. A command has all of the person's rights, so it waits for their yes:
//! every one, the first of a request, or none, as they chose (`crate::place`). What the person presses
//! beside the chat is not asked about.

use std::path::PathBuf;

use chat::Work;
use gpui::{App, AsyncApp};
use serde_json::{Value, json};

use super::{Place, Stands, Whose, environments, held};
use crate::desk::Question;
use crate::place::{self, Asks};
use crate::sessions::{self, documents};
use crate::store::Store;
use crate::host;

/// This computer, as it stood when the work was asked for.
pub struct ThisComputer {
    /// The folder the agents' own are in, as the settings have it.
    home: String,
    asks: Asks,
    /// Whose work it is; none: the person's own, who is not asked.
    whose: Option<Whose>,
    /// The app's own state, where no agent's files reach.
    closed: Option<PathBuf>,
}

impl ThisComputer {
    /// Or why no agent works here now.
    pub fn of(cx: &mut App) -> Result<ThisComputer, String> {
        crate::with_store(cx, |store| {
            let wish = place::wish(store)?;
            host::computer(&wish.home)?;
            Ok(ThisComputer { home: wish.home, asks: wish.asks, whose: None, closed: host::state_folder(store) })
        })?
    }

    /// The same for an agent in this folder: in one it made by `env.create`, only while the settings let
    /// agents ask for that. A quest is no request: what "the first of a request" asks once is asked for
    /// each command there, but for those its own yes holds for.
    pub fn for_an_agent(folder: &str, whose: Whose, cx: &mut App) -> Result<ThisComputer, String> {
        let mut here = ThisComputer::of(cx)?;
        here.whose = Some(whose);
        if whose == Whose::Quest && here.asks == Asks::OnceARequest {
            here.asks = Asks::EveryCommand;
        }
        let home = host::computer(&here.home)?.home;
        crate::with_store(cx, |store| environments::may_work_here(store, &home, folder))??;
        Ok(here)
    }

    /// A yes given before holds for the rest of the request it was given to, where the person chose that.
    fn must_ask(&self, cx: &App) -> bool {
        match self.asks {
            Asks::EveryCommand => true,
            Asks::OnceARequest => !self.whose.and_then(|whose| held(whose, cx)).is_some_and(|held| held.may_run),
            Asks::Never => false,
        }
    }
}

impl Place for ThisComputer {
    async fn ready(&mut self, _: &mut AsyncApp) -> Result<String, String> {
        Ok("this computer".to_string())
    }

    fn question(&self, work: &Work, cx: &mut App) -> Result<Option<Question>, String> {
        let (tool, by, folder, command) = match work {
            Work::Run { folder, command, by } => ("terminal.run", by, folder, command),
            Work::Start { folder, command, by, .. } => ("terminal.start", by, folder, command),
            _ => return Ok(None),
        };
        if !self.must_ask(cx) {
            return Ok(None);
        }
        let mut shown = json!({ "agent": by, "folder": folder, "command": told_whole(command) });
        if self.asks == Asks::OnceARequest {
            shown["yes means"] = json!("this command and every other one until the request has ended");
        }
        Ok(Some(Question { tool: format!("{tool}, on this computer"), shown, ..Question::default() }))
    }

    async fn act(&self, what: &str, given: &Value) -> Result<String, String> {
        host::on_this_computer(&self.home, self.closed.as_deref(), what, &given.to_string()).await
    }

    /// (Let go of, the work ends itself: `crate::computer`.)
    async fn let_go(&self, _: &Work) -> Result<(), String> {
        Ok(())
    }
}

/// The command as it is run. A letter that is drawn as nothing, or turns the line round, is written out:
/// it would hide a part of the command from the one who is asked.
pub fn told_whole(command: &str) -> String {
    let is_hidden = |letter: char| (letter.is_control() && letter != '\n') || matches!(letter, '\u{ad}' | '\u{61c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}' | '\u{e0000}'..='\u{e007f}');
    command.chars().map(|letter| if is_hidden(letter) { letter.escape_unicode().to_string() } else { letter.to_string() }).collect()
}

/// It is always there, where there is one.
pub fn stands(cx: &mut App) -> Stands {
    match ThisComputer::of(cx) {
        Ok(_) => Stands::Here,
        Err(why) => Stands::Nowhere(why),
    }
}

/// The person's own shell in an agent's folder on this computer, by its name in `terminals`: the one that
/// runs there already, else a new session, which the server page lists too. That page goes on showing what
/// it showed: the instance open there is the one that agents of the sandbox work in.
pub fn terminal_in_folder(folder: &str, cx: &mut App) -> Result<String, String> {
    if let Some(id) = crate::with_store(cx, |store| open_in(store, folder))? {
        return Ok(id);
    }
    let id = crate::with_store(cx, |store| new_terminal(store, folder))??;
    crate::look_and_reload(cx)?;
    Ok(id)
}

fn new_terminal(store: &dyn Store, folder: &str) -> Result<String, String> {
    sessions::start_in(store, "shell", Some("native"), Some(folder)).map(|session| session.id)
}

fn open_in(store: &dyn Store, folder: &str) -> Option<String> {
    let real = host::folder_for_a_terminal(Some(folder)).ok()?;
    let is_it = |session: &sessions::Session| session.mode == dry_core::machine::Mode::Native && session.kind == "shell" && session.state.alive() && session.folder == real;
    documents::all(store, &mut Vec::new()).into_iter().rfind(is_it).map(|session| session.id)
}

#[cfg(all(test, not(any(target_family = "wasm", target_os = "ios"))))]
mod tests;
