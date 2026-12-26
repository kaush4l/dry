//! log.rs: the working log of one who works on a mission: what it was told and by whom, what it said to itself, each
//! call with what came of it, how it said it stands, and what it said at the end. And the calls alone, of everybody.
//!
//! ```text
//!   its chat ─► chat's `steps` ─► told ─► "You · 10:21", and the words
//!                              ├► said ─► a quiet line
//!                              ├► calls ─► call and what it gave; pressed, all of it, and the way to its prompt
//!                              └► reply ─► "It says · 10:24", and the words
//! ```

use chat::mission::{Agent, LEADS, Mission};
use chat::quest::Turn;
use chat::quest::steps::{self, Step, Steps};
use chat::quest::watch::short;
use dry_core::ui::word;
use engine::Called;
use engine::format::block;
use engine::react::untold;

use super::missions::{ACTIONS, LOG, Line, PROMPT, Page, begins};
use crate::tasks::some;

/// How many steps of a log, and calls of all, are there before the rest is asked for.
const LAST: usize = 40;
const LAST_CALLS: usize = 120;
/// The most letters of a call on its line and of what it gave; the most lines and letters of what is unfolded.
const CALL: usize = 90;
const GAVE: usize = 28;
const UNFOLDED: usize = 60;
const LONGEST: usize = 6000;
/// What is said for more than one screen is cut there until it is asked for.
const SAID: usize = 900;
/// As the file that is open: all of the log is.
const ALL: &str = "all";

/// The steps of one, as its chat and its trace have them.
fn steps(page: &Page, mission: &Mission, agent: &Agent) -> Steps {
    let is_over = agent.stands != chat::mission::Stands::AtWork || mission.state != chat::mission::State::AtWork;
    let turn = Turn { chat: mission.chat(&agent.name), ended: is_over.then(String::new), ..Turn::default() };
    steps::of(page.files, &turn).unwrap_or_default()
}

/// Whom something said in a chat is from, and what.
#[derive(Debug, PartialEq)]
enum From {
    You,
    Maker,
    /// One it made, and what it is: "done", "how it stands".
    Made(String, String),
    App,
}

fn heard(words: &str) -> (From, &str) {
    let words = words.trim();
    let words = words.rsplit_once(" (letter ").filter(|(_, n)| n.ends_with(')') && n.len() < 9).map_or(words, |(words, _)| words);
    let Some(rest) = words.strip_prefix("From ") else { return (From::App, words) };
    let Some((who, said)) = rest.split_once(": ") else { return (From::App, words) };
    match who {
        "the person" => (From::You, said),
        "your lead" => (From::Maker, said),
        // (What follows is the app's own, and stands on the page Goal.)
        _ if who.ends_with(", who made you") => (From::Maker, said.split("\n\nIt is made when:").next().unwrap_or(said)),
        _ => who.split_once(", ").map_or((From::App, words), |(name, about)| (From::Made(name.into(), about.into()), said)),
    }
}

pub fn lines(page: &Page, mission: &Mission, agent: &Agent) -> Vec<Line> {
    let steps = steps(page, mission, agent);
    let is_all = page.opened.file.as_deref() == Some(ALL);
    let left = if is_all { 0 } else { steps.each.len().saturating_sub(LAST) };
    let mut lines = Vec::new();
    if agent.name == LEADS {
        lines.push(said(page, agent, &format!("{} · {}", page.say(word::QUESTS_YOU_NAME), Page::time(&mission.began)), &mission.paper.mission, is_all));
    } else if let Some((at, words)) = &steps.given {
        lines.extend(told(page, mission, agent, words, at, is_all));
    }
    if left > 0 {
        lines.push(some([("text", Some(page.say.fill(word::QUESTS_ALL_STEPS, &[("count", &steps.each.len().to_string())]))), ("page", Some(LOG.into())), ("file", Some(ALL.into()))]));
    }
    let mut n = 0;
    for (at, step) in steps.each.iter().enumerate() {
        let of = Of { page, mission, agent, is_all, prompt: number(&steps, step) };
        let more = of.step(step, &mut n);
        if at >= left {
            lines.extend(more);
        }
    }
    if let Some(doing) = page.doing(mission, agent) {
        lines.push(some([("event", Some(doing)), ("sign", Some("now".into()))]));
    }
    lines
}

/// The number of a step's prompt among all, from 1.
fn number(steps: &Steps, step: &Step) -> Option<usize> {
    let at = &step.prompt.as_ref()?.at;
    steps.trace.prompts.iter().position(|prompt| prompt.at == *at).map(|at| at + 1)
}

fn said(page: &Page, of: &Agent, over: &str, words: &str, is_all: bool) -> Line {
    // (The marks of a heavier word are not drawn here.)
    let words = words.trim().replace("**", "");
    let is_cut = !is_all && words.chars().count() > SAID;
    let cut: String = words.chars().take(SAID).collect();
    let mut line = some([("over", Some(over.into())), ("said", Some(if is_cut { format!("{cut}…") } else { words }))]);
    if is_cut {
        line.extend(some([("see", Some(page.say(word::QUESTS_READ_WHOLE))), ("see-page", Some(LOG.into())), ("see-file", Some(ALL.into())), ("see-item", see_item(of))]));
    }
    line
}

fn told(page: &Page, mission: &Mission, agent: &Agent, words: &str, at: &str, is_all: bool) -> Option<Line> {
    let (from, words) = heard(words);
    let over = |who: String| format!("{who} · {}", Page::time(at));
    Some(match from {
        From::App if words == "Begin." => return None,
        From::App => some([("over", Some(over(page.say(word::QUESTS_THE_APP)))), ("thought", Some(short(words, SAID)))]),
        From::You => said(page, agent, &over(page.say(word::QUESTS_YOU_NAME)), words, is_all),
        From::Maker => said(page, agent, &over(page.name(mission, &agent.parent)), words, is_all),
        From::Made(name, about) => {
            let stands = (about == "how it stands").then(|| in_words(page, words));
            let words = stands.as_deref().unwrap_or(words);
            let about = match about.as_str() {
                "how it stands" => page.say(word::QUESTS_HOW_IT_STANDS),
                "done" => page.say(word::QUESTS_IS_DONE),
                "stuck" => page.say(word::QUESTS_SIGN_STUCK),
                "asks" => page.say(word::QUESTS_IT_ASKS),
                "stopped" => page.say(word::QUESTS_SIGN_OFF),
                _ => about,
            };
            said(page, agent, &over(format!("{} · {about}", page.name(mission, &name))), words, is_all)
        }
    })
}

/// What each part of a status is called: in a letter, and to the person.
const PARTS: [(&str, dry_core::ui::Word); 5] =
    [("done", word::QUESTS_STATUS_DONE), ("now", word::QUESTS_STATUS_NOW), ("next", word::QUESTS_STATUS_NEXT), ("stuck", word::QUESTS_STATUS_STUCK), ("proof", word::QUESTS_STATUS_PROOF)];

/// A status as a letter has it, with its parts named to the person.
fn in_words(page: &Page, words: &str) -> String {
    let line = |line: &str| match line.split_once(": ").and_then(|(name, rest)| Some((PARTS.iter().find(|(known, _)| *known == name)?.1, rest))) {
        Some((name, rest)) => format!("{}: {rest}", page.say(name)),
        None => line.to_string(),
    };
    words.lines().map(line).collect::<Vec<_>>().join("\n")
}

/// One who works, for its steps.
struct Of<'a> {
    page: &'a Page<'a>,
    mission: &'a Mission,
    agent: &'a Agent,
    is_all: bool,
    prompt: Option<usize>,
}

impl Of<'_> {
    /// `n`: the number of the last call before it.
    fn step(&self, step: &Step, n: &mut usize) -> Vec<Line> {
        let page = self.page;
        let mut lines: Vec<Line> = step.told.iter().filter_map(|words| told(page, self.mission, self.agent, words, &step.at, self.is_all)).collect();
        if !step.said.trim().is_empty() {
            lines.push(some([("thought", Some(step.said.trim().into()))]));
        }
        for called in &step.calls {
            *n += 1;
            match called.name.as_str() {
                "status" => lines.push(self.status(called, &step.at)),
                _ => lines.extend(call(page, called, LOG, *n, self.agent, self.prompt)),
            }
        }
        if let Some(reply) = &step.reply {
            lines.push(said(page, self.agent, &format!("{} · {}", page.say(word::QUESTS_IT_SAYS), Page::time(&step.at)), reply, self.is_all));
        }
        if let Some(problem) = &step.problem {
            lines.push(some([("event", Some(page.say.fill(word::QUESTS_NO_ANSWER, &[("why", &short(problem, CALL * 2))]))), ("sign", Some("failed".into()))]));
        }
        lines
    }

    /// How it said it stands.
    fn status(&self, called: &Called, at: &str) -> Line {
        let page = self.page;
        let parts = block::parts(&called.input, PARTS.len()).unwrap_or_default();
        let words: Vec<String> = PARTS.iter().zip(&parts).filter(|(_, part)| !part.text.trim().is_empty()).map(|((_, name), part)| format!("{}: {}", page.say(*name), part.lines().trim())).collect();
        some([("over", Some(format!("{} · {}", begins(&page.say(word::QUESTS_HOW_IT_STANDS)), Page::time(at)))), ("said", Some(words.join("\n")))])
    }
}

/// A call and what it gave, in a line; the one that is open with all of that under it. `of`: whose it is.
fn call(page: &Page, called: &Called, on: &str, n: usize, of: &Agent, prompt: Option<usize>) -> Vec<Line> {
    let result = untold(&called.result);
    let is_open = page.opened.step == Some(n);
    let line = some([
        ("called", Some(short(&format!("{}({})", called.name, what(called)), CALL))),
        ("gave", Some(gave(called, page))),
        ("went", Some(if failed(called) { "failed" } else { "did" }.into())),
        ("open", is_open.then(|| "yes".into())),
        ("page", Some(on.into())),
        // (Pressed again it is folded.)
        ("step", (!is_open).then(|| n.to_string())),
    ]);
    let mut lines = vec![line];
    if is_open {
        let given = block::parts(&called.input, usize::MAX).map(|parts| parts.iter().map(|part| part.lines()).collect::<Vec<_>>().join("\n")).unwrap_or_else(|_| called.input.clone());
        let given = (given.contains('\n') || given.chars().count() > CALL).then(|| cut(page, &given));
        let mut more = some([("code", Some([given, Some(cut(page, result))].into_iter().flatten().filter(|text| !text.trim().is_empty()).collect::<Vec<_>>().join("\n\n")))]);
        more.extend(some([("see", prompt.map(|_| page.say(word::QUESTS_SEE_PROMPT))), ("see-page", Some(PROMPT.into())), ("see-step", prompt.map(|n| n.to_string())), ("see-item", see_item(of))]));
        lines.push(more);
    }
    lines
}

/// Whose page a way leads to: the super agent's is that of all.
pub fn see_item(of: &Agent) -> Option<String> {
    (of.name != LEADS).then(|| of.name.clone())
}

/// What it was given, in a line: the first of it, for that is the file, the command or the page.
fn what(called: &Called) -> String {
    let first = block::parts(&called.input, usize::MAX).ok().and_then(|parts| Some(parts.first()?.lines()));
    chat::mission::list::one_line(&first.unwrap_or_else(|| called.input.clone()))
}

/// The number a command ended with, where it is one.
fn exit(result: &str) -> Option<i32> {
    result.trim_end().rsplit_once("[exit ")?.1.trim_end_matches(']').parse().ok()
}

fn failed(called: &Called) -> bool {
    called.has_failed() || exit(untold(&called.result)).is_some_and(|code| code != 0)
}

/// What came of it, in a word or two.
fn gave(called: &Called, page: &Page) -> String {
    let result = untold(&called.result);
    if let Some(code) = exit(result) {
        return format!("exit {code}");
    }
    if called.has_failed() {
        return page.say(word::QUESTS_WENT_WRONG);
    }
    let lines = |text: &str| page.count(text.lines().count(), word::QUESTS_LINES_ONE, word::QUESTS_LINES);
    match called.name.as_str() {
        "files.write" | "files.edit" => block::parts(&called.input, usize::MAX).ok().and_then(|parts| Some(lines(&parts.last()?.lines()))).unwrap_or_default(),
        _ if result.trim().lines().count() > 1 => lines(result.trim()),
        _ => short(result.trim().trim_start_matches("this computer: "), GAVE),
    }
}

/// The first of a long text, with how much is left.
pub fn cut(page: &Page, text: &str) -> String {
    let text = text.trim_end();
    let every = text.lines().count();
    let mut kept: String = text.lines().take(UNFOLDED).collect::<Vec<_>>().join("\n");
    if kept.chars().count() > LONGEST {
        kept = kept.chars().take(LONGEST).collect::<String>() + "…";
    }
    if every > UNFOLDED {
        kept += &format!("\n… {}", page.say.fill(word::QUESTS_MORE_LINES, &[("count", &(every - UNFOLDED).to_string())]));
    }
    kept
}

/// Every call of everybody, or of one, in the order they were made: who made it stands over those it made one after another.
pub fn actions(page: &Page, mission: &Mission, agent: Option<&Agent>) -> Vec<Line> {
    let mut every: Vec<(String, &Agent, Called, Option<usize>)> = Vec::new();
    for one in mission.crew.iter().filter(|one| agent.is_none_or(|agent| agent.name == one.name)) {
        let steps = steps(page, mission, one);
        for step in &steps.each {
            every.extend(step.calls.iter().filter(|called| called.name != "status").map(|called| (step.at.clone(), one, called.clone(), number(&steps, step))));
        }
    }
    every.sort_by(|one, other| one.0.cmp(&other.0));
    if every.is_empty() {
        return vec![some([("quiet", Some(page.say(word::QUESTS_NONE_YET)))])];
    }
    let left = every.len().saturating_sub(LAST_CALLS);
    let mut lines = Vec::new();
    if left > 0 {
        lines.push(some([("quiet", Some(page.say.fill(word::QUESTS_LAST_OF, &[("last", &LAST_CALLS.to_string()), ("count", &every.len().to_string())])))]));
    }
    let mut before = String::new();
    for (n, (at, who, called, prompt)) in every.iter().enumerate().skip(left) {
        let over = if agent.is_some() { Page::time(at).to_string() } else { format!("{} · {}", page.name(mission, &who.name), Page::time(at)) };
        if over != before {
            lines.push(some([("over", Some(over.clone()))]));
            before = over;
        }
        lines.extend(call(page, called, ACTIONS, n + 1, who, *prompt));
    }
    lines
}

/// The files that were opened and those that were written, each with who did it last and when, by their paths in the folder.
#[derive(Default)]
pub struct Touched {
    pub opened: Vec<String>,
    pub written: Vec<(String, String, String)>,
}

pub fn touched(page: &Page, mission: &Mission, agent: Option<&Agent>) -> Touched {
    let mut touched = Touched::default();
    let mut every: Vec<(String, String, String)> = Vec::new();
    for one in mission.crew.iter().filter(|one| agent.is_none_or(|agent| agent.name == one.name)) {
        let said = page.files.messages(&mission.chat(&one.name)).unwrap_or_default();
        for message in said.iter().filter(|message| message.role == engine::Role::Tool) {
            let Some(called) = Called::read(&message.words).filter(|called| !called.has_failed()) else { continue };
            let file = what(&called).trim_start_matches("./").to_string();
            match called.name.as_str() {
                "files.open" if !touched.opened.contains(&file) => touched.opened.push(file),
                "files.write" | "files.edit" => every.push((message.at.clone(), file, one.name.clone())),
                _ => {}
            }
        }
    }
    every.sort();
    touched.written = every.into_iter().rev().map(|(at, file, who)| (file, who, at)).collect();
    touched
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_word_in_a_chat_is_told_by_whom_it_is_from() {
        assert_eq!(heard("From the person: larger, please (letter 7)"), (From::You, "larger, please"));
        assert_eq!(heard("From shop, who made you: The cart: add and remove\n\nIt is made when: says(a): b"), (From::Maker, "The cart: add and remove"));
        assert_eq!(heard("From page, how it stands: done: a (letter 12)"), (From::Made("page".into(), "how it stands".into()), "done: a"));
        assert_eq!(heard("Nobody is at work. (letter 3)"), (From::App, "Nobody is at work."));
        // A bracket of its own is no letter's number.
        assert_eq!(heard("From the person: as in (letter to my aunt)").1, "as in (letter to my aunt)");
    }

    #[test]
    fn a_command_that_ended_with_another_number_than_0_failed() {
        let called = |result: &str| Called { name: "terminal.run".into(), input: "a".into(), result: result.into() };
        assert_eq!((exit("this computer: no\n[exit 1]"), exit("fine")), (Some(1), None));
        assert!(failed(&called("x\n[exit 1]")) && !failed(&called("x\n[exit 0]")) && failed(&called("error: no such file")));
    }
}
