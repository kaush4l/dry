//! plan.rs: where an agent is in its phases, and what is on their checklists. It gives the engine an
//! artifact: the model adds to a checklist, ticks what is done, and goes on to the next phase once
//! nothing is open.
//!
//! ```text
//! ## plan
//! Phase 2 of 3: build
//! 1. plan: done. A to-do list in store.py and app.py.
//! 2. build: now. Write the files, and run each part as soon as it can run.
//! 3. check: ahead. Prove that it does what was asked, by running it.
//!
//! {the goal of build}
//! Its checklist:
//! 1. [x] store.py
//! 2. [ ] app.py
//! ```
//!
//! Like the skills that are open, it is kept nowhere: it is read back from the history's `plan.…`
//! lines, and its `skills.open` ones: a skill opened puts its own checklist on that of the phase the
//! agent is in. When every phase is done, the person's next request begins a new plan.
//!
//! A phase's file may be changed after a line was kept. So what is read back is what the line's
//! result says in words, `ticked: ["app.py"]`, `design is done`: never the number in the call.
//!
//! An item that begins with a call, `skills.open(skeleton)`, is ticked by that call and not by the
//! model's word.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use crate::format::block;
use crate::message::{Message, REPLIED, Role};
use crate::phase::{Phase, items};
use crate::skill::Skill;
use crate::tool::{Artifact, Called, Live, Part, Tool, at_once};

/// The phases, in order. One is being worked on, unless all are done.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Plan {
    pub steps: Vec<Step>,
    pub word: Word,
}

/// The person's word on the phase that is worked on, for one the agent's file names (`ask: design`):
/// its work is shown to them before the next begins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Word {
    #[default]
    NotAsked,
    /// The phase is finished, and the agent waits.
    Awaited,
    /// They answered: the agent goes on, or back in the same phase to what they want otherwise.
    Given,
}

/// One phase as it stands.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub name: String,
    pub description: String,
    pub standing: Standing,
    /// Each item of its checklist, and whether it is done.
    pub items: Vec<(String, bool)>,
    /// What the agent said it did, once it is done.
    pub summary: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    Done,
    Now,
    Ahead,
}

impl Step {
    /// Its open items, each with its number: `2. app.py`.
    fn open_items(&self) -> Vec<String> {
        self.items.iter().enumerate().filter(|(_, (_, done))| !done).map(|(n, (item, _))| format!("{}. {item}", n + 1)).collect()
    }

    fn add(&mut self, item: &str) {
        if !self.items.iter().any(|(known, _)| same(known, item)) {
            self.items.push((item.to_string(), false));
        }
    }
}

impl Plan {
    /// A plan at its first phase.
    fn begun(phases: &[Phase]) -> Self {
        let step = |(n, phase): (usize, &Phase)| Step {
            name: phase.name.clone(),
            description: phase.description.clone(),
            standing: if n == 0 { Standing::Now } else { Standing::Ahead },
            items: phase.items().into_iter().map(|item| (item, false)).collect(),
            summary: None,
        };
        Plan { steps: phases.iter().enumerate().map(step).collect(), word: Word::NotAsked }
    }

    /// The place of the phase that is worked on; none when all are done.
    pub fn now(&self) -> Option<usize> {
        self.steps.iter().position(|step| step.standing == Standing::Now)
    }

    /// Nothing is left to do: every phase is done, or only the last is left, with all of it ticked.
    fn is_over(&self) -> bool {
        self.now().is_none_or(|at| at + 1 == self.steps.len() && self.word != Word::Awaited && self.steps[at].open_items().is_empty())
    }

    fn at(&self) -> Result<usize, String> {
        self.now().ok_or_else(|| "every phase is done: reply to the person, or go back with plan.back(phase, why)".to_string())
    }

    fn named(&self, name: &str) -> Option<usize> {
        self.steps.iter().position(|step| same(&step.name, name))
    }

    fn change(&mut self, verb: &str, input: &str) -> Result<String, String> {
        if input.trim().is_empty() {
            return Err(format!("plan.{verb} needs words: {}", USES.iter().find(|(name, _)| *name == verb).map_or("", |(_, example)| example)));
        }
        match verb {
            "add" => self.add(input),
            "done" => self.done(input),
            "next" => self.next(input),
            "back" => self.back(input),
            "skip" => self.skip(input),
            other => Err(format!("plan has no {other}")),
        }
    }

    /// `item`, or `phase, item`; several items on lines of their own.
    fn add(&mut self, input: &str) -> Result<String, String> {
        let given = block::parts(input, 2).map_err(|problem| problem.to_string())?;
        let phase = given.first().filter(|_| given.len() == 2).and_then(|part| self.named(&part.text));
        // A block is a list of items: what stands before it can only be the phase.
        if let ([named, list], None) = (given.as_slice(), phase) && list.exact && list.text.contains('\n') {
            return Err(format!("no phase named {} (there are: {}): plan.add(check, the items as a block)", named.text, self.names()));
        }
        let (at, text) = match phase {
            Some(at) => (at, given[1].lines()),
            None => (self.at()?, block::unwrapped(input)),
        };
        let step = &mut self.steps[at];
        if step.standing == Standing::Done {
            return Err(format!("{} is done; plan.back({}, why) goes back to it", step.name, step.name));
        }
        let items: Vec<&str> = text.lines().map(bare).filter(|item| !item.is_empty()).collect();
        if items.is_empty() {
            return Err("give the item: plan.add(build, app.py: the command line)".to_string());
        }
        items.iter().for_each(|item| step.add(item));
        Ok(format!("{ADDED}{}: {}", step.name, items.join("; ")))
    }

    /// Puts these on the checklist of the phase that is worked on, or of the one an item names while
    /// that is still ahead: `check: the tests pass`. One that any phase has already is not put there
    /// again: a skill may be closed and opened as often as there is need. Gives what is new, each
    /// with its phase.
    fn offer(&mut self, items: &[String]) -> Vec<String> {
        let Some(now) = self.now() else { return Vec::new() };
        let mut new = Vec::new();
        for item in items {
            let named = item.split_once(": ").and_then(|(phase, item)| Some((self.named(phase)?, item)));
            let (at, item) = named.map_or((now, item.as_str()), |(at, item)| (if self.steps[at].standing == Standing::Ahead { at } else { now }, item));
            if !self.steps.iter().any(|step| step.items.iter().any(|(known, _)| same(known, item))) {
                self.steps[at].add(item);
                new.push(format!("{}: {item}", self.steps[at].name));
            }
        }
        new
    }

    fn done(&mut self, input: &str) -> Result<String, String> {
        let at = self.at()?;
        let step = &mut self.steps[at];
        let mut ticked = Vec::new();
        for place in places(step, input)? {
            step.items[place].1 = true;
            ticked.push(step.items[place].0.clone());
        }
        let ticked = format!("{TICKED}{}", serde_json::json!(ticked));
        let open = step.open_items();
        match open.is_empty() {
            true => Ok(format!("{ticked}. {} go on with plan.next(what was done)", nothing_open(&step.name))),
            false => Ok(format!("{ticked}. Still open in {}: {}", step.name, open.join("; "))),
        }
    }

    /// Ticks what a kept line says was ticked, where it is still on the checklist.
    fn done_again(&mut self, result: &str) {
        let Some(at) = self.now() else { return };
        for (item, done) in &mut self.steps[at].items {
            *done |= ticked_in(result).iter().any(|ticked| same(ticked, item));
        }
    }

    /// Ends the phase that a kept line says was ended. False when it cannot: the line is of a plan
    /// with other phases than today's.
    fn next_again(&mut self, summary: &str, result: &str) -> bool {
        if result == AWAITED {
            self.word = Word::Awaited;
            return true;
        }
        let is_last = self.steps.iter().filter(|step| step.standing != Standing::Done).count() == 1;
        let ended = match result == EVERY_DONE {
            true => self.now().filter(|_| is_last),
            false => result.split_once(IS_DONE).and_then(|(phase, _)| self.named(phase)),
        };
        if let Some(at) = ended.filter(|at| self.steps[*at].standing != Standing::Done) {
            self.end(at, one_line(summary));
        }
        ended.is_some()
    }

    /// Whether a kept line says that nothing was open any more in the last phase: that work was over,
    /// whatever is on its checklist today.
    fn was_over(&self, result: &str) -> bool {
        self.now().is_some_and(|at| at + 1 == self.steps.len() && result.contains(&nothing_open(&self.steps[at].name)))
    }

    /// Whether a kept `add` can be done again: the phase it says it added to is there, and is the one
    /// its call would add to today.
    fn may_add_again(&self, input: &str, result: &str) -> bool {
        let Some((phase, _)) = result.strip_prefix(ADDED).and_then(|rest| rest.split_once(": ")) else { return false };
        let is_named = input.split_once(',').is_some_and(|(first, _)| same(first, phase));
        self.named(phase).is_some_and(|at| is_named || self.now() == Some(at))
    }

    fn next(&mut self, summary: &str) -> Result<String, String> {
        let at = self.at()?;
        let open = self.steps[at].open_items();
        if !open.is_empty() {
            return Err(format!("{} is not finished. Open on its checklist: {}. Do each, and tick it with plan.done(its number)", self.steps[at].name, open.join("; ")));
        }
        Ok(self.end(at, one_line(summary)))
    }

    /// Ends this phase. The one worked on is then the first that is neither done nor passed over. The
    /// person's word on that one stays when it is another that ends.
    fn end(&mut self, at: usize, summary: String) -> String {
        if self.now() == Some(at) {
            self.word = Word::NotAsked;
        }
        self.steps[at].standing = Standing::Done;
        self.steps[at].summary = Some(summary);
        let ended = format!("{}{IS_DONE}", self.steps[at].name);
        if self.now().is_some() {
            return ended;
        }
        let Some(next) = self.steps.iter_mut().find(|step| step.standing == Standing::Ahead) else { return EVERY_DONE.to_string() };
        next.standing = Standing::Now;
        format!("{ended}. The phase is now {}", next.name)
    }

    /// `phase, why`: passes over one that is worked on or ahead. Whether it may be is the planner's to say.
    fn skip(&mut self, input: &str) -> Result<String, String> {
        let (at, why) = self.named_with_why(input, "plan.skip(skeleton, no new file is needed)")?;
        if self.steps[at].standing == Standing::Done {
            return Err(format!("{} is done already", self.steps[at].name));
        }
        Ok(self.end(at, format!("Passed over: {why}")))
    }

    /// The two parts of `back` and `skip`: the place of the phase, and the reason in a line.
    fn named_with_why(&self, input: &str, example: &str) -> Result<(usize, String), String> {
        let given = block::parts(input, 2).map_err(|problem| problem.to_string())?;
        let [phase, why] = given.as_slice() else { return Err(format!("say the phase and why: {example}")) };
        let at = self.named(&phase.text).ok_or_else(|| format!("no phase named {} (there are: {})", phase.text, self.names()))?;
        Ok((at, one_line(&why.text)))
    }

    fn names(&self) -> String {
        self.steps.iter().map(|step| step.name.as_str()).collect::<Vec<_>>().join(", ")
    }

    /// What was found is the first thing to do there, and what was proved after it is proved again.
    fn back(&mut self, input: &str) -> Result<String, String> {
        let (to, why) = self.named_with_why(input, "plan.back(build, the list is not saved)")?;
        if self.now().is_some_and(|now| to > now) {
            return Err(format!("{} is still ahead; plan.next(what was done) goes on", self.steps[to].name));
        }
        for step in &mut self.steps[to + 1..] {
            step.standing = Standing::Ahead;
            step.summary = None;
            step.items.iter_mut().for_each(|(_, done)| *done = false);
        }
        self.word = Word::NotAsked;
        let step = &mut self.steps[to];
        step.standing = Standing::Now;
        step.summary = None;
        step.items.retain(|(item, _)| !same(item, &why));
        step.add(&why);
        Ok(format!("back in {}, with one more item: {why}", step.name))
    }
}

/// What the results say, which are read back from the history.
const TICKED: &str = "ticked: ";
const ADDED: &str = "added to ";
const IS_DONE: &str = " is done";
const EVERY_DONE: &str = "every phase is done: reply to the person";

fn nothing_open(phase: &str) -> String {
    format!("Nothing is open in {phase}:")
}

/// The items a result says it ticked. None of a line from before they were written there.
fn ticked_in(result: &str) -> Vec<String> {
    let list = result.strip_prefix(TICKED).unwrap_or_default();
    serde_json::Deserializer::from_str(list).into_iter().next().and_then(Result::ok).unwrap_or_default()
}

/// The skills that an item asks to open, any one of them: `skills.open(web-app) or skills.open(bun-app)`.
fn asked_skills(item: &str) -> Vec<&str> {
    const OPEN: &str = "skills.open(";
    if !item.starts_with(OPEN) {
        return Vec::new();
    }
    item.split(OPEN).filter_map(|rest| rest.split_once(')')).map(|(skill, _)| skill.trim()).collect()
}

/// Each tool, with an example of its input.
const USES: [(&str, &str); 5] = [("skip", "plan.skip(skeleton, no new file is needed)"), ("add", "plan.add(build, app.py: the command line)"), ("done", "plan.done(2)"), ("next", "plan.next(what was done)"), ("back", "plan.back(build, what is to be mended)")];

/// The items meant: by number, `2` or `1, 3`, or one by its words.
fn places(step: &Step, input: &str) -> Result<Vec<usize>, String> {
    let numbers: Option<Vec<usize>> = input.split([',', ' ']).filter(|part| !part.is_empty() && *part != "and").map(|part| part.trim_matches(['.', '#', '[', ']']).parse().ok()).collect();
    let open = || step.open_items().join("; ");
    if let Some(numbers) = numbers.filter(|numbers| !numbers.is_empty()) {
        let missing = numbers.iter().find(|number| **number == 0 || **number > step.items.len());
        return match missing {
            Some(number) => Err(format!("{} has no item {number}. Open: {}", step.name, open())),
            None => Ok(numbers.into_iter().map(|number| number - 1).collect()),
        };
    }
    let words = bare(input).to_lowercase();
    let items: Vec<String> = step.items.iter().map(|(item, _)| item.to_lowercase()).collect();
    if let Some(at) = items.iter().position(|item| *item == words) {
        return Ok(vec![at]);
    }
    let near: Vec<usize> = (0..items.len()).filter(|at| items[*at].contains(&words) || words.contains(&items[*at])).collect();
    match near.as_slice() {
        [at] => Ok(vec![*at]),
        [] => Err(format!("no item of {} says that. Open: {}. Give the item's number", step.name, open())),
        _ => Err(format!("more than one item of {} says that. Open: {}. Give the item's number", step.name, open())),
    }
}

/// An item without what a list puts before it: `- [ ] app.py`, `2. app.py`.
fn bare(item: &str) -> &str {
    let item = item.trim().trim_start_matches("- ").trim_start_matches("* ");
    let number = item.len() - item.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let item = if number > 0 { item[number..].strip_prefix(". ").unwrap_or(item) } else { item };
    ["[ ]", "[x]"].iter().find_map(|mark| item.strip_prefix(mark)).unwrap_or(item).trim()
}

fn same(one: &str, other: &str) -> bool {
    one.trim().eq_ignore_ascii_case(other.trim())
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The phases of one engine, and its plan through them.
#[derive(Clone)]
pub struct Planner {
    phases: Arc<Vec<Phase>>,
    /// The skills that can be opened, for their checklists.
    skills: Arc<Vec<Skill>>,
    /// The phases whose work the person sees before the next begins.
    asks: Arc<Vec<String>>,
    plan: Arc<Mutex<Plan>>,
    /// The skills that are open.
    open: Arc<Mutex<BTreeSet<String>>>,
    marks: Arc<Mutex<Marks>>,
}

/// What is known of the plan besides how it stands.
#[derive(Debug, Clone, Copy, Default)]
struct Marks {
    /// This request's reply reached the person.
    was_shown: bool,
    /// The history tells of a plan that is over, or of one with other phases: the person's next
    /// request begins a new one.
    is_past: bool,
}

impl Planner {
    pub fn new(phases: Vec<Phase>, skills: Arc<Vec<Skill>>, asks: Vec<String>) -> Self {
        let plan = Plan::begun(&phases);
        Planner { phases: Arc::new(phases), skills, asks: Arc::new(asks), plan: Arc::new(Mutex::new(plan)), open: Arc::default(), marks: Arc::default() }
    }

    /// One call of the plan's tools. The end of a phase the person wants to see waits for their word.
    fn change(&self, verb: &str, input: &str) -> Result<String, String> {
        let mut plan = self.plan.lock().unwrap();
        if verb == "done" && !input.trim().is_empty() {
            self.may_tick(&plan.steps[plan.at()?], input)?;
        }
        if verb == "skip" {
            let (at, _) = plan.named_with_why(input, "plan.skip(skeleton, no new file is needed)")?;
            self.may_skip(&plan.steps[at].name)?;
        }
        let ends_asked = verb == "next" && plan.word != Word::Given && plan.now().is_some_and(|now| self.is_asked(&plan.steps[now].name) && plan.steps[now].open_items().is_empty());
        if !ends_asked {
            let said = plan.change(verb, input)?;
            self.tick_opened(&mut plan);
            return Ok(said);
        }
        plan.word = Word::Awaited;
        Ok(AWAITED.to_string())
    }

    /// An item that asks for a skill is not ticked by saying so, while this agent can open one of them.
    fn may_tick(&self, step: &Step, input: &str) -> Result<(), String> {
        let can_be_opened = |item: &str| asked_skills(item).iter().any(|asked| self.skills.iter().any(|skill| skill.name == *asked));
        match places(step, input)?.into_iter().map(|place| &step.items[place]).find(|(item, done)| !done && can_be_opened(item)) {
            Some((item, _)) => Err(format!("nothing was ticked. This one is ticked by the call it names, once you make it: {item}")),
            None => Ok(()),
        }
    }

    /// Ticks every item that asks for a skill that is open.
    fn tick_opened(&self, plan: &mut Plan) {
        let open = self.open.lock().unwrap();
        for (item, done) in plan.steps.iter_mut().flat_map(|step| &mut step.items) {
            *done |= asked_skills(item).iter().any(|asked| open.contains(*asked));
        }
    }

    fn is_asked(&self, phase: &str) -> bool {
        self.asks.iter().any(|asked| same(asked, phase))
    }

    fn may_skip(&self, phase: &str) -> Result<(), String> {
        let is_optional = self.phases.iter().any(|known| same(&known.name, phase) && known.optional);
        match (is_optional, self.is_asked(phase)) {
            (_, true) => Err(format!("the person wants to see {phase}: do it, however short")),
            (false, _) => Err(format!("{phase} is always done: what it takes is on its checklist")),
            _ => Ok(()),
        }
    }

    pub fn plan(&self) -> Plan {
        self.plan.lock().unwrap().clone()
    }

    /// The person asked for something: after a finished plan that is new work, with a plan of its own.
    /// It is their word on a phase only when that phase was shown to them.
    pub fn asked(&self) {
        let mut plan = self.plan.lock().unwrap();
        let marks = std::mem::take(&mut *self.marks.lock().unwrap());
        if plan.is_over() || marks.is_past {
            *plan = self.begun();
        }
        if plan.word == Word::Awaited {
            plan.word = if marks.was_shown { Word::Given } else { Word::NotAsked };
        }
    }

    /// A reply went to the person.
    pub fn replied(&self) {
        self.marks.lock().unwrap().was_shown = true;
    }

    /// A new plan, with the checklists of the skills that are still open.
    fn begun(&self) -> Plan {
        let mut plan = Plan::begun(&self.phases);
        let open = self.open.lock().unwrap().clone();
        for skill in self.skills.iter().filter(|skill| open.contains(&skill.name)) {
            plan.offer(&items(&skill.content));
        }
        self.tick_opened(&mut plan);
        plan
    }

    /// A skill was opened: its checklist joins that of the phase. In words, what was put there; empty
    /// when nothing was.
    pub fn opened(&self, skill: &str) -> String {
        let Some(skill) = self.skills.iter().find(|known| known.name == skill) else { return String::new() };
        self.open.lock().unwrap().insert(skill.name.clone());
        let mut plan = self.plan.lock().unwrap();
        let new = plan.offer(&items(&skill.content));
        self.tick_opened(&mut plan);
        if new.is_empty() { String::new() } else { format!(". Put on your checklists: {}", new.join("; ")) }
    }

    pub fn closed(&self, skill: &str) {
        self.open.lock().unwrap().remove(skill);
    }

    /// A call of the plan's tools as the history kept it, done again.
    fn change_again(&self, called: &Called) {
        let mut plan = self.plan.lock().unwrap();
        match called.name.as_str() {
            "done" => {
                self.marks.lock().unwrap().is_past |= plan.was_over(&called.result);
                plan.done_again(&called.result);
            }
            "next" if plan.next_again(&called.input, &called.result) => {}
            // The last phase of another plan: that work is over, and today's phases begin.
            "next" if called.result == EVERY_DONE => *plan = self.begun(),
            "next" => self.marks.lock().unwrap().is_past = true,
            "add" if !plan.may_add_again(&called.input, &called.result) => {}
            // It was done then. It can fail now only where a phase's file was changed since: the plan
            // goes by the new file.
            verb => {
                // More was found to do after all.
                self.marks.lock().unwrap().is_past = false;
                drop(plan.change(verb, &called.input));
            }
        }
        self.tick_opened(&mut plan);
    }

    /// What is still to be done, in words; none when every phase is done, or the person has the word.
    pub fn unfinished(&self) -> Option<String> {
        let plan = self.plan();
        let now = plan.now()?;
        if plan.word == Word::Awaited || plan.is_over() {
            return None;
        }
        let open = plan.steps[now].open_items();
        let open = if open.is_empty() { "nothing is open on its checklist, so plan.next(what was done) goes on".to_string() } else { format!("open on its checklist: {}", open.join("; ")) };
        let ahead: Vec<&str> = plan.steps[now + 1..].iter().map(|step| step.name.as_str()).collect();
        let ahead = if ahead.is_empty() { String::new() } else { format!(". Still ahead: {}", ahead.join(", ")) };
        Some(format!("the phase {} is not done; {open}{ahead}", plan.steps[now].name))
    }

    /// The tools `plan.add`, `plan.done`, `plan.next` and `plan.back`; `plan.skip` where a phase may be.
    pub fn artifact(&self) -> Artifact {
        let tool = |name: &'static str, args: &[&str], description: &str| {
            let planner = self.clone();
            let call = at_once(move |input| planner.change(name, input));
            Part::Tool(Tool { name: name.into(), description: description.into(), args: args.iter().map(|arg| arg.to_string()).collect(), call })
        };
        let mut parts = vec![
            tool("add", &["phase", "item"], "Adds an item to a phase's checklist, or several as a block, each on a line of its own: add(build, app.py: the command line)."),
            tool("done", &["item"], "Ticks items of the phase you are in, by their numbers: done(1, 3). Only once a tool has shown that they are done."),
            tool("next", &["summary"], "Ends the phase you are in and goes on to the next, with what was done or settled in a sentence or two. Refused while an item is open."),
            tool("back", &["phase", "why"], "Goes back to an earlier phase, when something there must be mended: back(build, the list is not saved)."),
        ];
        if self.phases.iter().any(|phase| phase.optional) {
            parts.push(tool("skip", &["phase", "why"], "Passes over a phase that is worked on or ahead, when this work does not need it: skip(skeleton, no new file is needed)."));
        }
        Artifact { name: "plan".into(), description: "The phases of your work and the checklist of each. Work through them in order.".into(), parts, context: Some(Arc::new(self.clone())) }
    }
}

impl Live for Planner {
    fn context(&self) -> String {
        let plan = self.plan();
        let line = |(n, step): (usize, &Step)| {
            let about = match step.standing {
                Standing::Done => format!("done. {}", step.summary.as_deref().unwrap_or_default()),
                Standing::Now => format!("now. {}", step.description),
                Standing::Ahead => format!("ahead. {} (on its checklist: {})", step.description, step.items.len()),
            };
            format!("{}. {}: {about}", n + 1, step.name)
        };
        let lines = plan.steps.iter().enumerate().map(line).collect::<Vec<_>>().join("\n");
        let Some(now) = plan.now() else { return format!("Every phase is done.\n{lines}") };
        let step = &plan.steps[now];
        let items: Vec<String> = step.items.iter().enumerate().map(|(n, (item, done))| format!("{}. [{}] {item}", n + 1, if *done { 'x' } else { ' ' })).collect();
        let items = if items.is_empty() { "(nothing on it yet)".to_string() } else { items.join("\n") };
        let word = match plan.word {
            Word::NotAsked => String::new(),
            Word::Awaited => format!("\n{AWAITED}"),
            Word::Given => format!("\nThe person has seen {0} and answered: # Quest is what they said. When they agree, plan.next(what was settled). When they want it otherwise, plan.back({0}, what they want), change it, and show it again.", step.name),
        };
        format!("You are in phase {} of {}: {}\n{lines}\n\n{}\nIts checklist:\n{items}{word}", now + 1, plan.steps.len(), step.name, self.phases[now].goal())
    }

    fn replay(&self, messages: &[Message]) {
        for message in messages {
            match message.role {
                Role::Person => self.asked(),
                Role::Ended if message.words == REPLIED => self.replied(),
                _ => {}
            }
            match Called::done_in(message, "skills") {
                Some(called) if called.name == "open" => drop(self.opened(&called.input)),
                Some(called) => self.closed(&called.input),
                None => {}
            }
            if let Some(called) = Called::done_in(message, "plan") {
                self.change_again(&called);
            }
        }
    }
}

const AWAITED: &str = "The person wants to see this before you go on: reply now with what you settled, in short, where it can be read, and ask whether it is right.";

#[cfg(test)]
mod tests {
    use super::*;

    fn planner() -> Planner {
        let phase = |name: &str, text: &str| Phase { name: name.into(), description: format!("About {name}."), optional: name == "build", text: text.into() };
        Planner::new(vec![phase("plan", "Settle it.\n- [ ] Name the files"), phase("build", "Write it."), phase("check", "Prove it.\n- [ ] The tests pass\n- [ ] The program was used")], Arc::default(), Vec::new())
    }

    fn change(planner: &Planner, verb: &str, input: &str) -> Result<String, String> {
        planner.change(verb, input)
    }

    #[test]
    fn a_phase_is_left_only_when_nothing_on_its_checklist_is_open() {
        let planner = planner();
        change(&planner, "add", "build, <<<\n- [ ] store.py, the data\n2. app.py\n>>>").unwrap();
        assert!(change(&planner, "next", "Settled.").unwrap_err().contains("1. Name the files"));
        assert!(change(&planner, "add", "phase, <<<\nbuild\na.py\n>>>").unwrap_err().contains("no phase named phase"));
        assert!(change(&planner, "done", "name THE files").unwrap().contains("plan.next"));
        assert_eq!(change(&planner, "next", "Two\nfiles.").unwrap(), "plan is done. The phase is now build");
        let shown = planner.context();
        assert!(shown.contains("1. plan: done. Two files.\n2. build: now. About build.\n3. check: ahead."), "{shown}");
        assert!(shown.contains("Write it.\nIts checklist:\n1. [ ] store.py, the data\n2. [ ] app.py"), "{shown}");
    }

    #[test]
    fn a_reply_ends_the_last_phase_once_all_of_it_is_ticked_and_the_next_request_begins_anew() {
        let planner = planner();
        change(&planner, "done", "1").unwrap();
        change(&planner, "next", "Settled.").unwrap();
        assert!(planner.unfinished().unwrap().contains("the phase build is not done; nothing is open"));
        change(&planner, "next", "Written.").unwrap();
        assert!(planner.unfinished().unwrap().contains("1. The tests pass"));
        change(&planner, "done", "1, 2").unwrap();
        assert_eq!(planner.unfinished(), None);
        planner.asked();
        assert_eq!(planner.plan().now(), Some(0));
    }

    #[test]
    fn an_item_is_found_by_number_or_by_words_and_never_guessed() {
        let planner = planner();
        change(&planner, "done", "1").unwrap();
        change(&planner, "next", "Settled.").unwrap();
        change(&planner, "add", "write app.py, with a command line").unwrap();
        change(&planner, "add", "write store.py").unwrap();
        assert!(change(&planner, "done", "write").unwrap_err().contains("more than one"));
        assert!(change(&planner, "done", "the icon").unwrap_err().contains("1. write app.py, with a command line; 2. write store.py"));
        assert!(change(&planner, "done", "3").is_err());
        change(&planner, "done", "1, 2").unwrap();
        assert!(planner.plan().steps[1].items.iter().all(|(_, done)| *done));
    }

    #[test]
    fn going_back_adds_what_is_to_be_mended_and_unticks_what_was_proved_after() {
        let planner = planner();
        for (verb, input) in [("done", "1"), ("next", "a"), ("next", "b"), ("done", "1")] {
            change(&planner, verb, input).unwrap();
        }
        assert!(change(&planner, "back", "publish, why").unwrap_err().contains("plan, build, check"));
        change(&planner, "back", "build, it is not saved").unwrap();
        let plan = planner.plan();
        assert_eq!((plan.now(), plan.steps[1].items.clone()), (Some(1), vec![("it is not saved".to_string(), false)]));
        assert_eq!(plan.steps[2].items[0], ("The tests pass".to_string(), false));
        assert!(planner.unfinished().unwrap().contains("Still ahead: check"));
    }

    #[test]
    fn a_phase_that_may_be_is_passed_over_from_where_the_work_is_and_no_other() {
        let planner = planner();
        assert!(change(&planner, "skip", "check, it is small").unwrap_err().contains("check is always done"));
        assert_eq!(change(&planner, "skip", "build, only a word changes").unwrap(), "build is done");
        change(&planner, "done", "1").unwrap();
        assert_eq!(change(&planner, "next", "Settled.").unwrap(), "plan is done. The phase is now check");
        assert!(planner.context().contains("2. build: done. Passed over: only a word changes"));
        change(&planner, "back", "build, a file is missing").unwrap();
        assert_eq!(change(&planner, "skip", "build, it was there").unwrap(), "build is done. The phase is now check");
    }

    #[test]
    fn a_phase_the_person_asked_to_see_waits_for_their_word_and_is_shown_again_after_a_change() {
        let planner = Planner { asks: Arc::new(vec!["plan".into()]), ..planner() };
        assert!(change(&planner, "next", "Settled.").unwrap_err().contains("not finished"));
        change(&planner, "done", "1").unwrap();
        assert!(change(&planner, "next", "Settled.").unwrap().contains("reply now"));
        assert_eq!((planner.plan().word, planner.plan().now(), planner.unfinished()), (Word::Awaited, Some(0), None));
        // Stopped before its reply: they have seen nothing yet.
        planner.asked();
        assert!(!planner.context().contains("# Quest is what they said"));
        assert!(change(&planner, "next", "Settled.").unwrap().contains("reply now"));
        // Passing over what is ahead takes nothing from the phase they are to see.
        change(&planner, "skip", "build, small").unwrap();
        assert_eq!(planner.plan().word, Word::Awaited);
        planner.replied();
        planner.asked();
        assert!(planner.context().contains("# Quest is what they said"));
        change(&planner, "back", "plan, two files").unwrap();
        change(&planner, "done", "two files").unwrap();
        assert!(change(&planner, "next", "Two files.").unwrap().contains("reply now"));
        planner.replied();
        planner.asked();
        change(&planner, "skip", "build, small").unwrap();
        assert_eq!(change(&planner, "next", "Two files.").unwrap(), "plan is done. The phase is now check");
    }

    #[test]
    fn a_skill_opened_puts_its_checklist_on_the_phase_it_is_opened_in_and_only_once() {
        let skill = Skill { name: "web".into(), description: String::new(), content: "Serve it.\n- [ ] The server answers\n- [ ] Name the files\n- [ ] check: The page was seen\n- [ ] press: Add".into() };
        let planner = Planner { skills: Arc::new(vec![skill]), ..planner() };
        assert_eq!(planner.opened("web"), ". Put on your checklists: plan: The server answers; check: The page was seen; plan: press: Add");
        change(&planner, "done", "1, 2, 3").unwrap();
        change(&planner, "next", "Settled.").unwrap();
        assert_eq!((planner.opened("web"), planner.opened("other")), (String::new(), String::new()));
        assert_eq!(planner.plan().steps[1].items, []);
    }

    /// Another engine of the same agent, after its phases' files were changed to these.
    fn read_back(kept: &[Called], phases: &[(&str, &str)]) -> Plan {
        let phase = |(name, text): &(&str, &str)| Phase { name: name.to_string(), description: String::new(), optional: false, text: text.to_string() };
        let planner = Planner::new(phases.iter().map(phase).collect(), Arc::default(), Vec::new());
        planner.replay(&kept.iter().map(|called| Message::now(Role::Tool, called.write())).collect::<Vec<_>>());
        planner.plan()
    }

    fn kept(planner: &Planner, calls: &[(&str, &str)]) -> Vec<Called> {
        calls.iter().map(|(verb, input)| Called::new(&format!("plan.{verb}"), input, planner.change(verb, input))).collect()
    }

    #[test]
    fn a_tick_is_read_back_by_its_words_and_one_that_is_no_longer_there_ticks_nothing() {
        let planner = planner();
        let kept = kept(&planner, &[("add", "a \"quoted\" thing; and more"), ("done", "1, 2")]);
        assert!(kept[1].result.starts_with("ticked: [\"Name the files\",\"a \\\"quoted\\\" thing; and more\"]. Nothing is open"), "{}", kept[1].result);
        let plan = read_back(&kept, &[("plan", "- [ ] Draw it\n- [ ] Name the files")]);
        assert_eq!(plan.steps[0].items, [("Draw it".to_string(), false), ("Name the files".to_string(), true), ("a \"quoted\" thing; and more".to_string(), true)]);
        let old = Called { name: "plan.done".into(), input: "1".into(), result: "ticked. Nothing is open in plan: go on".into() };
        assert_eq!(read_back(&[old], &[("plan", "- [ ] Draw it")]).steps[0].items, [("Draw it".to_string(), false)]);
    }

    #[test]
    fn a_phase_is_read_back_as_done_by_its_name_and_finished_work_of_other_phases_begins_a_new_plan() {
        let planner = planner();
        let mut kept = kept(&planner, &[("done", "1"), ("next", "Settled."), ("add", "app.py"), ("done", "1"), ("next", "Written.")]);
        let today = [("design", "- [ ] Draw it"), ("plan", "- [ ] Name the files"), ("build", ""), ("check", "")];
        let plan = read_back(&kept, &today);
        assert_eq!(plan.steps.iter().map(|step| (step.standing, step.items.len())).collect::<Vec<_>>(), [(Standing::Now, 1), (Standing::Done, 1), (Standing::Done, 0), (Standing::Ahead, 0)]);
        kept.extend([("done", "1, 2"), ("next", "Seen.")].map(|(verb, input)| Called::new(&format!("plan.{verb}"), input, planner.change(verb, input))));
        assert_eq!(planner.plan().now(), None);
        let plan = read_back(&kept, &today);
        assert_eq!((plan.now(), plan.steps[2].standing), (Some(0), Standing::Ahead));
    }

    #[test]
    fn old_work_that_was_over_stays_over_when_the_checklists_have_changed_since() {
        // As they were kept before a tick had its words; the last phase ended with the reply.
        let line = |name: &str, input: &str, result: &str| Message::now(Role::Tool, Called { name: name.into(), input: input.into(), result: result.into() }.write());
        let kept = [
            Message::now(Role::Person, "a list"),
            line("plan.done", "1", "ticked. Nothing is open in plan: go on with plan.next(what was done)"),
            line("plan.next", "Settled.", "plan is done. The phase is now build"),
            line("plan.next", "Written.", "build is done. The phase is now check"),
            line("plan.done", "1, 2", "ticked. Nothing is open in check: go on with plan.next(what was done)"),
            Message::now(Role::Ended, REPLIED),
        ];
        for phases in [["plan", "build", "check"], ["design", "build", "check"]] {
            let phase = |name: &&str| Phase { name: name.to_string(), description: String::new(), optional: false, text: "- [ ] Something new".into() };
            let planner = Planner::new(phases.iter().map(phase).collect(), Arc::default(), Vec::new());
            planner.replay(&kept);
            planner.asked();
            let plan = planner.plan();
            assert_eq!((plan.now(), plan.steps[1].standing), (Some(0), Standing::Ahead), "{phases:?}");
            assert!(plan.steps.iter().all(|step| step.items == [("Something new".to_string(), false)]));
        }
    }

    #[test]
    fn a_new_plan_has_the_checklists_of_the_skills_that_are_still_open() {
        let skill = |name: &str| Skill { name: name.into(), description: String::new(), content: format!("- [ ] check: The {name} was seen") };
        let planner = Planner { skills: Arc::new(vec![skill("web"), skill("bun")]), ..planner() };
        planner.opened("web");
        planner.opened("bun");
        planner.closed("bun");
        for (verb, input) in [("done", "1"), ("next", "a"), ("next", "b"), ("done", "1, 2, 3, 4"), ("next", "c")] {
            change(&planner, verb, input).unwrap();
        }
        planner.asked();
        let items: Vec<String> = planner.plan().steps[2].items.iter().map(|(item, _)| item.clone()).collect();
        assert_eq!(items, ["The tests pass", "The program was used", "The web was seen"]);
    }

    #[test]
    fn an_item_that_names_a_skill_is_ticked_by_opening_it_and_not_by_the_models_word() {
        let skill = |name: &str| Skill { name: name.into(), description: String::new(), content: String::new() };
        let phase = Phase { name: "plan".into(), description: String::new(), optional: false, text: "- [ ] skills.open(web) or skills.open(bun)\n- [ ] skills.open(gone)\n- [ ] Name the files".into() };
        let planner = Planner::new(vec![phase], Arc::new(vec![skill("web"), skill("bun")]), Vec::new());
        assert!(change(&planner, "done", "1, 3").unwrap_err().contains("ticked by the call it names"));
        // A skill the agent does not have cannot be opened: it may be ticked.
        change(&planner, "done", "2, 3").unwrap();
        planner.opened("bun");
        assert_eq!(planner.unfinished(), None);
        planner.asked();
        assert_eq!(planner.plan().steps[0].items.iter().map(|(_, done)| *done).collect::<Vec<_>>(), [true, false, false]);
        change(&planner, "done", "2, 3").unwrap();
        planner.closed("bun");
        planner.asked();
        assert!(!planner.plan().steps[0].items[0].1);
    }
}
