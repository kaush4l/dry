//! join.rs: a worker's copy of the folder, and how it comes back into it. The code does it, one copy at a time, so
//! that the folder is never half of two things.
//!
//! ```text
//!   the folder ─► {folder}.copies/{name}/from    as it was then
//!              └► {folder}.copies/{name}/own     where the worker is
//!
//!   its reply ─► the proof, in its copy ─► what differs? ─► into the folder ─► the proof once more ─► committed
//!                     │ fails                 │ changed on both sides                │ fails
//!                     └► back to it           └► joined line by line                 └► taken out again, its maker is told
//!                                                  │ the same lines: back to it, with both ways in its copy
//!                                                  └ no text, or gone on one side: its maker is told
//! ```
//!
//! The copy goes once it was taken in. One that was not stays, for whoever looks into it.

use std::future::{Future, poll_fn};
use std::pin::pin;
use std::sync::Arc;
use std::task::Poll;

use engine::{Stop, Store};

use super::shown::end_of;
use super::{NO_LONGER, Question, after, change, cycle, news};
use crate::desk::Work;
use crate::folder::{Home, Runs};

/// The name of a worker's own copy, below `{folder}.copies/`; and that of how the folder was then.
pub(super) fn own(name: &str) -> String {
    format!("{name}/own")
}

fn from(name: &str) -> String {
    format!("{name}/from")
}

fn beside(name: &str) -> String {
    format!("{name}/beside")
}

/// For each file, by its path: how the folder has it now and how the copy has it become one text in the copy, and the
/// copy counts from then on as made from the folder as it is now. `one`: they went together; `marked`: both ways stand there
/// where they do not; `not`: it is no text, or is gone on one side.
const JOIN: &str = r#"join() {
  for in in "$from" "$own" .; do
    if [ ! -f "$in/$1" ] || [ -L "$in/$1" ]; then as_it_is "$1"; echo "not $1"; return; fi
  done
  one=$own/$1.joined
  if command -v git > /dev/null; then git merge-file -p -L 'the folder' -L before -L 'your copy' "./$1" "$from/$1" "$own/$1" > "$one" 2> /dev/null; else diff3 -m -E -L 'the folder' -L before -L 'your copy' "./$1" "$from/$1" "$own/$1" > "$one"; fi
  how=$?
  if [ $how = 0 ]; then how=one; elif [ $how -lt 128 ] && grep -q '^>>>>>>> your copy' "$one"; then how=marked; else how=not; fi
  if [ $how != not ]; then cat "$one" > "$own/$1"; fi
  if [ $how = marked ]; then echo "$1" >> "$own.marked"; fi
  rm -f "$one"; as_it_is "$1"; echo "$how $1"
}
as_it_is() {
  rm -rf "$from/$1"
  if [ -e "./$1" ] || [ -L "./$1" ]; then mkdir -p "$(dirname "$from/$1")"; cp -RPp "./$1" "$from/$1"; fi
}"#;

/// (An empty `.git` is what a held command found in its place where there was none.)
const BEGINS_GIT: &str = "[ -f .git ] || [ -e .git/HEAD ] || git init -q";

/// The mission's folder on its machine, for what the code does there itself.
#[derive(Clone)]
pub(super) struct Main {
    pub home: Home,
    /// Whose commands these are, for who ends them when the mission is stopped.
    pub by: String,
    pub files: Arc<dyn Store>,
    /// Of the agent whose work this is done for.
    pub stop: Stop,
}

/// Why a copy did not come into the folder.
#[derive(Debug, PartialEq)]
pub(super) enum Not {
    /// These were changed on both sides, and cannot be made one text.
    Both(Vec<String>),
    /// In these the same lines were changed on both sides: both ways stand in the copy, for whoever made it to join.
    Marked(Vec<String>),
    Failed(String),
}

type Did = Result<String, String>;

/// Which files belong to a step that is kept.
pub(super) enum Step<'a> {
    Of(&'a [String]),
    /// All that is other, but for what others are in the middle of.
    AllBut(&'a [String]),
}

/// More than so many files are not named one by one.
const MOST_NAMED: usize = 300;

fn quoted(word: &str) -> String {
    format!("'{}'", word.replace('\'', r"'\''"))
}

impl Main {
    async fn does(&self, work: Work) -> Did {
        self.home.ask(work).await.map(|said| said.words)
    }

    async fn runs(&self, command: &str) -> Did {
        let mut does = pin!(self.does(Work::Run { folder: self.home.folder(), command: command.into(), by: self.by.clone() }));
        // (One that runs comes to its end: git, killed in the middle, would leave the folder locked.)
        loop {
            let seen = news();
            let is_ended = self.stop.is_set();
            if is_ended {
                self.asks_no_more(command);
            }
            let mut changed = pin!(after(seen));
            let mut ends = pin!(self.stop.or_stopped(Box::pin(std::future::pending::<()>())));
            let came = poll_fn(|cx| match does.as_mut().poll(cx) {
                Poll::Ready(came) => Poll::Ready(Some(came)),
                Poll::Pending if changed.as_mut().poll(cx).is_ready() || !is_ended && ends.as_mut().poll(cx).is_ready() => Poll::Ready(None),
                Poll::Pending => Poll::Pending,
            });
            if let Some(came) = came.await {
                return came;
            }
        }
    }

    /// Whoever this was for was ended: the person is not asked for a yes to it any more, and it is not run.
    fn asks_no_more(&self, command: &str) {
        let Some((mission, by)) = self.by.split_once('.') else { return };
        let is_this = |question: &&mut Question| question.is_open() && question.from == by && question.command.as_deref() == Some(command);
        // (A mission that was forgotten meanwhile asks nothing.)
        let _ = change(&self.files, mission, |mission| Ok(mission.asked.iter_mut().filter(is_this).for_each(|question| question.answer = Some(NO_LONGER.into()))));
    }

    fn left(&self) -> Vec<String> {
        cycle::managing(&self.files).left_out.split(',').map(|name| name.trim().to_string()).filter(|name| !name.is_empty()).collect()
    }

    /// A copy for a worker, as the folder is now. One of the same name from before goes.
    pub async fn copies(&self, name: &str) -> Did {
        // (Nothing may have been made there yet: this makes the folder.)
        self.does(Work::Room { folder: self.home.folder() }).await?;
        self.does(Work::Copy { folder: self.home.folder(), from: None, to: from(name) }).await?;
        self.does(Work::Copy { folder: self.home.folder(), from: Some(from(name)), to: own(name) }).await
    }

    /// The folder as it is before anybody works in it, for whoever looks later at what was changed.
    pub async fn keeps_how_it_was(&self, name: &str) -> Did {
        self.does(Work::Room { folder: self.home.folder() }).await?;
        self.does(Work::Copy { folder: self.home.folder(), from: None, to: super::before(name) }).await
    }

    /// The folder is one that git keeps, before anybody works in it: whoever works there may not make it one.
    pub async fn is_kept(&self) -> Did {
        self.runs(BEGINS_GIT).await
    }

    /// Whether this worker's copy is there still, whole.
    pub async fn has_copy(&self, name: &str) -> bool {
        self.differs(name).await.is_ok()
    }

    /// What this worker changed comes into the folder: the names of the files. Where another changed one of them since, the
    /// two are joined first; where they do not go together nothing comes in.
    pub async fn takes_in(&self, name: &str) -> Result<Vec<String>, Not> {
        let of = |differs: &[String], how: &str| differs.iter().filter_map(|line| line.strip_prefix(how)).map(|file| file.trim_start_matches("./").to_string()).collect::<Vec<_>>();
        let marked = self.marked(name).await.map_err(Not::Failed)?;
        if !marked.is_empty() {
            return Err(Not::Marked(marked));
        }
        let mut differs = self.differs(name).await.map_err(Not::Failed)?;
        let both = of(&differs, "both ");
        if !both.is_empty() {
            let came = self.joins(name, &both).await.map_err(Not::Failed)?;
            for (how, not) in [("not ", Not::Both as fn(Vec<String>) -> Not), ("marked ", Not::Marked)] {
                let files = of(&came, how);
                if !files.is_empty() {
                    return Err(not(files));
                }
            }
            differs = self.differs(name).await.map_err(Not::Failed)?;
        }
        self.moves(&from(name), &own(name), &beside(name)).await.map_err(Not::Failed)?;
        Ok(of(&differs, "own "))
    }

    /// Makes one of what the folder and the copy have of these files: a line for each, how that went.
    async fn joins(&self, name: &str, files: &[String]) -> Result<Vec<String>, String> {
        let copy = |copy: String| quoted(&crate::desk::copy_of(&self.home.folder(), &copy));
        let mut lines = Vec::new();
        // (A machine keeps only the end of what a command says where that is long.)
        for some in files.chunks(50) {
            let each: String = some.iter().map(|file| format!("\njoin {}", quoted(file))).collect();
            let said = self.runs(&format!("from={} own={}\n{JOIN}{each}", copy(from(name)), copy(own(name)))).await?;
            let came = said.lines().filter_map(|line| ["one ", "marked ", "not "].iter().find_map(|how| Some(&line[line.find(how)?..]))).map(str::to_string);
            lines.extend(came.filter(|line| some.iter().any(|file| line.ends_with(&format!(" {file}")))));
        }
        if lines.len() == files.len() { Ok(lines) } else { Err(format!("{} could not be joined", files.join(", "))) }
    }

    /// The files of its copy in which both ways stand still.
    async fn marked(&self, name: &str) -> Result<Vec<String>, String> {
        let own = quoted(&crate::desk::copy_of(&self.home.folder(), &own(name)));
        let looks = format!("own={own}\nif [ -f \"$own.marked\" ]; then sort -u \"$own.marked\" | while IFS= read -r file; do if grep -q '^>>>>>>> your copy' \"$own/$file\" 2> /dev/null; then echo \"marked: $file\"; fi; done; fi");
        Ok(self.runs(&looks).await?.lines().filter_map(|line| Some(line.split_once("marked: ")?.1.to_string())).collect())
    }

    /// What was taken in goes out of the folder again.
    pub async fn takes_out(&self, name: &str) -> Did {
        self.moves(&own(name), &from(name), &beside(name)).await
    }

    async fn moves(&self, from: &str, to: &str, beside: &str) -> Did {
        self.does(Work::TakeIn { folder: self.home.folder(), from: from.into(), to: to.into(), beside: beside.into(), into: None, left: self.left() }).await
    }

    /// Every line of the comparison: a machine says only so many at once.
    async fn differs(&self, name: &str) -> Result<Vec<String>, String> {
        let mut lines: Vec<String> = Vec::new();
        loop {
            let said = self.does(Work::Compare { folder: self.home.folder(), from: from(name), to: own(name), left: self.left(), after: lines.len() }).await?;
            // (`instance 1: all 12`, then a line for each file: `own ./a.txt`.)
            let mut came = said.rsplit_once("[exit ").map_or(&said[..], |(said, _)| said).lines().map(str::trim).filter(|line| !line.is_empty());
            let all = came.next().and_then(|first| first.rsplit_once("all ")?.1.trim().parse::<usize>().ok()).ok_or_else(|| end_of(&said))?;
            let more: Vec<String> = came.map(str::to_string).collect();
            let is_end = more.is_empty() || lines.len() + more.len() >= all;
            lines.extend(more);
            if is_end {
                return Ok(lines);
            }
        }
    }

    /// Keeps the folder as it is now under this name, so that each step can be put back. Nothing leaves this machine.
    /// (A folder's own hooks run as they would for the person; one that refuses is told of.)
    pub async fn commits(&self, what: &str, step: Step<'_>) -> Did {
        let what = what.replace('\'', "’");
        let adds = match step {
            // (One that was made and is gone again was never git's: that is no fault.)
            Step::Of(files) if files.len() <= MOST_NAMED => format!("for file in {}; do git add -A -- \":(literal)$file\" 2> /dev/null; done; true", files.iter().map(|file| quoted(file)).collect::<Vec<_>>().join(" ")),
            step => {
                let left: String = self.left().iter().map(|name| format!(" ':(exclude,glob)**/{name}' ':(exclude,glob)**/{name}/**'")).collect();
                let others: String = if let Step::AllBut(files) = step { files.iter().map(|file| format!(" {}", quoted(&format!(":(exclude,literal){file}")))).collect() } else { String::new() };
                format!("git add -A -- .{left}{others}")
            }
        };
        self.runs(&format!("{BEGINS_GIT}; {adds} && {{ git diff --cached --quiet || git -c user.name=dry -c user.email=dry@localhost commit -q -m '{what}'; }}")).await
    }

    pub async fn throws_away(&self, name: &str) -> Did {
        self.does(Work::Remove { folder: self.home.folder(), copy: name.into() }).await
    }

    /// How these files are in the folder and how in the copy, for whoever is to make one of the two.
    pub async fn both(&self, name: &str, files: &[String]) -> String {
        let theirs = crate::desk::copy_of(&self.home.folder(), &own(name));
        let each: Vec<String> = files.iter().take(3).map(|file| format!("diff -u {} {}", quoted(file), quoted(&format!("{theirs}/{file}")))).collect();
        let said = self.runs(&format!("{{ {}; }} | head -c 8000", each.join("; "))).await.unwrap_or_else(|why| why);
        format!("What stands in the folder (-) and in its copy (+):\n{said}")
    }

    /// Ends every command that goes on by itself in these folders: how many. An error names one that does not end.
    pub async fn ends_runs(&self, folders: &[String]) -> Result<usize, String> {
        self.ends(folders, "").await
    }

    /// The same in the folder itself, but for one of this name.
    pub async fn ends_runs_but(&self, name: &str) -> Result<usize, String> {
        self.ends(&[self.home.folder()], name).await
    }

    async fn ends(&self, folders: &[String], but: &str) -> Result<usize, String> {
        let mut ended = 0;
        for folder in folders {
            let said = self.does(Work::Runs { folder: folder.clone() }).await?;
            let runs: Runs = serde_json::from_str(&said).map_err(|problem| problem.to_string())?;
            for run in runs.runs.iter().filter(|run| run.state != "ended" && run.folder == *folder && run.name != but) {
                self.does(Work::Stop { folder: folder.clone(), name: run.name.clone() }).await?;
                ended += 1;
            }
        }
        Ok(ended)
    }
}
