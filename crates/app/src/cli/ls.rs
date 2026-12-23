//! `dry ls`: the sessions and the instances the host keeps, one a line.
//!
//! ```text
//!   GET /v1/sessions  ──► ListedSessions ─┐    shell-1   shell   running              /Users/ada/notes
//!   GET /v1/instances ──► Listed ─────────┴──► shell-2   claude  ended (exit code 0)  /Users/ada
//!                                              helper-1  helper  waiting              Hello. What shall we do?
//! ```
//!
//! A line is: the id, the kind (a session's) or the engine (an
//! instance's), how it stands, then a session's folder or an instance's
//! last words. The columns are as wide as their longest entry, two spaces
//! apart, so a script may split a line on two spaces.
//!
//! With `--json` it is one object, each part as the host's server writes
//! it: `{"sessions":[SessionCard],"kinds":[…],"instances":[Summary]}`.
//! `kinds` are the kinds a new session can be of.

use dry_client::LocalHost;
use dry_core::instances::Summary;
use dry_core::remote::{Listed, ListedSessions, SessionCard};
use serde::Serialize;

use super::{Failed, Says, reach, words};

/// The most letters of an instance's last words on its line, and of how
/// something stands (why it failed may be many lines: `--json` has it whole).
const MOST_LAST: usize = 60;

/// What `dry ls --json` prints.
#[derive(Serialize)]
struct All {
    sessions: Vec<SessionCard>,
    kinds: Vec<String>,
    instances: Vec<Summary>,
}

/// List what the host keeps.
pub fn ls(host: &LocalHost, as_json: bool, says: &mut Says) -> Result<(), Failed> {
    let sessions: ListedSessions = reach::get(host, "/v1/sessions")?;
    let instances: Listed = reach::get(host, "/v1/instances")?;
    let all = All { sessions: sessions.sessions, kinds: sessions.kinds, instances: instances.instances };
    if as_json {
        return says.json(&all);
    }
    let lines = lines(&all.sessions, &all.instances);
    if lines.is_empty() {
        says.note("No session and no instance is kept here.");
    }
    for line in lines {
        says.line(&line)?;
    }
    Ok(())
}

/// One line for each session, then one for each instance.
fn lines(sessions: &[SessionCard], instances: &[Summary]) -> Vec<String> {
    let mut rows: Vec<[String; 4]> = Vec::new();
    for session in sessions {
        rows.push([session.id.clone(), session.kind.clone(), on_one_line(&words::session(&session.state)), session.folder.clone()]);
    }
    for instance in instances {
        rows.push([instance.id.clone(), instance.engine.clone(), on_one_line(&words::doing(&instance.doing)), on_one_line(&instance.last)]);
    }
    // Each of the first three columns is as wide as its longest entry.
    let wide = |column: usize| rows.iter().map(|row| row[column].chars().count()).max().unwrap_or(0);
    let (id, kind, state) = (wide(0), wide(1), wide(2));
    let line = |row: &[String; 4]| format!("{:id$}  {:kind$}  {:state$}  {}", row[0], row[1], row[2], row[3]).trim_end().to_string();
    rows.iter().map(line).collect()
}

/// Words as one line of at most `MOST_LAST` letters: every run of white
/// space a single space, and `…` where they were cut.
fn on_one_line(words: &str) -> String {
    let joined = words.split_whitespace().collect::<Vec<&str>>().join(" ");
    if joined.chars().count() <= MOST_LAST {
        return joined;
    }
    let cut: String = joined.chars().take(MOST_LAST - 1).collect();
    format!("{cut}…")
}

#[cfg(test)]
mod tests {
    use super::*;
    use dry_core::instances::Doing;
    use dry_core::machine::{Ended, Mode};
    use dry_core::remote::SessionState;

    fn session(id: &str, kind: &str, state: SessionState, folder: &str) -> SessionCard {
        SessionCard { id: id.into(), kind: kind.into(), mode: Mode::Native, state, folder: folder.into(), title: "zsh".into(), columns: 80, lines: 24, version: 1 }
    }

    fn instance(id: &str, doing: Doing, last: &str) -> Summary {
        let mut summary = dry_core::instances::fixture::asking().instance;
        (summary.id, summary.engine, summary.doing, summary.last) = (id.to_string(), "helper".to_string(), doing, last.to_string());
        summary
    }

    #[test]
    fn each_session_and_instance_is_a_line_in_columns_two_spaces_apart() {
        let sessions = [
            session("shell-1", "shell", SessionState::Running, "/Users/ada/notes"),
            session("claude-12", "claude", SessionState::Ended(Ended::Code(0)), "/Users/ada"),
        ];
        let instances = [instance("helper-1", Doing::Waiting, "Hello.\nWhat shall  we do?")];
        assert_eq!(
            lines(&sessions, &instances),
            [
                "shell-1    shell   running              /Users/ada/notes",
                "claude-12  claude  ended (exit code 0)  /Users/ada",
                "helper-1   helper  waiting              Hello. What shall we do?",
            ]
        );
        assert!(lines(&[], &[]).is_empty());
        // Why something failed may be many lines: here it is one, cut.
        let failed = instance("helper-3", Doing::Failed { why: "No model to ask: fill in A model to ask on the home page, named local,\nor make the file".into() }, "");
        assert_eq!(lines(&[], &[failed]), ["helper-3  helper  failed: No model to ask: fill in A model to ask on the home…"]);
        // Nothing to say after the state: no spaces left at the end.
        assert_eq!(lines(&[], &[instance("helper-2", Doing::Thinking, "")]), ["helper-2  helper  thinking"]);
    }

    #[test]
    fn long_last_words_are_cut_to_one_line() {
        let long = "word ".repeat(40);
        let line = on_one_line(&long);
        assert_eq!(line.chars().count(), MOST_LAST);
        assert!(line.ends_with('…') && !line.contains('\n'));
        assert_eq!(on_one_line("short"), "short");
    }
}
