//! lead.rs: the super agent. Its file is `roles/super-agent.md`; here is when it is asked, what it is told
//! then, and what it can do about it. It is asked in four moments, each with a chat and calls of its own:
//!
//! ```text
//!   what the person wants ─► begin ─┬─► a reply: that was all of it
//!                                   ├─► quest.ask: they are asked, and it begins again with their answers
//!                                   └─► job.start: the list of items, and the work goes on without it
//!   the person says more ─► hears ──┬► job.doubt · job.add · job.leave · quest.ask
//!                                   └► a reply: why nothing has to be done about it
//!   a sign (`watch.rs`) ──► decide ───► job.nudge · split · role · model · another · stop · ask
//!   nothing left to do ───► look back ► job.doubt: tried again · job.add: was overlooked · a reply: all is there
//! ```
//!
//! None of these is a tool that makes something: it makes who works, guides them and judges them. What the
//! person says is kept and given out by the code, to the letter; it can leave none of it out.
//!
//! It sees no file, no command and no screen: only the record. What it orders is held against the rules of a
//! job by code, and what is refused comes back to it with the reason. Once something is ordered its turn ends,
//! with no answer of the model for saying so.

use std::sync::{Arc, Mutex, PoisonError};

use engine::inference::Asked;
use engine::tool::{Artifact, Part, Tool, at_once};
use engine::{EngineSpec, Error, ReactEngine, Store};

use super::asks::{self, Question};
use super::cycle::{Watching, watching};
use super::depth::Told;
use super::form::{self, Form};
use super::how::How;
use super::tool::{self, QUEST};
use super::watch::{Sign, short};
use super::work::{At, Does, Hands, Lead, Off};
use super::{Quest, change, jobs, name_of, quest, quests};
use crate::desk::parts;
use crate::job::{self, Item, Job, State};
use crate::roles::{SUPER_AGENT, for_items, worker};
use crate::which::Pick;
use crate::memory;

/// The names of its artifacts, as its file has them.
const JOB: &str = "job";

struct SuperAgent(Hands);

/// Why the last list of items was refused; none once one was taken.
type Refused = Arc<Mutex<Option<String>>>;

impl Hands {
    /// The same hands, with the super agent over them. They share one stop.
    pub fn led(self) -> Hands {
        Hands { lead: Some(Arc::new(SuperAgent(Hands { lead: None, ..self.clone() }))), ..self }
    }
}

impl Lead for SuperAgent {
    fn begin<'a>(&'a self, name: &'a str) -> Asked<'a, Result<(), Error>> {
        Box::pin(self.reads(name))
    }

    fn hears<'a>(&'a self, job: &'a Job) -> Asked<'a, Result<String, Error>> {
        Box::pin(self.sees_to(job))
    }

    fn look_back<'a>(&'a self, job: &'a Job) -> Asked<'a, Result<(), Error>> {
        Box::pin(self.holds_against_the_words(job))
    }

    fn decide<'a>(&'a self, off: &'a Off) -> Asked<'a, Result<Does, Error>> {
        Box::pin(self.decides(off))
    }
}

impl SuperAgent {
    // ── What the person wants ────────────────────────────────────────────

    async fn reads(&self, name: &str) -> Result<(), Error> {
        let quest = quest(&self.0.files, name)?;
        // Why the last list was not taken: a reply after that ends nothing.
        let refused: Refused = Arc::default();
        // What they are asked is asked together, once.
        let asks = quest.questions.is_empty().then(|| self.ask(name));
        let parts = vec![artifact(QUEST, "What the person wants.", asks.into_iter().collect()), artifact(JOB, "The work on it, as a list of items.", vec![self.start(&quest, refused.clone())]), memory::artifact(&self.0.files, SUPER_AGENT).into()];
        let (hands, of) = (self.0.clone(), name.to_string());
        let missing = { let refused = refused.clone(); move || refused.lock().unwrap_or_else(PoisonError::into_inner).as_ref().map(|why: &String| format!("Nothing was started: {why}\n\nCall job.start with that put right. If there is nothing to do, reply with the whole answer.")) };
        let is_decided = move || jobs(&hands.files, &of).is_ok_and(|jobs| jobs.iter().any(|job| job.summary.is_none())) || super::quest(&hands.files, &of).is_ok_and(|quest| quest.questions.iter().any(Question::is_open));
        let Some(reply) = self.turn(name, "", parts, self.wanted(&quest)?, is_decided, missing).await? else { return Ok(()) };
        if let Some(why) = refused.lock().unwrap_or_else(PoisonError::into_inner).take() {
            return Err(Error::Stopped(format!("no work was begun: {}. The super agent said: {}", why.trim_end_matches('.'), short(&reply, self.0.watching().long))));
        }
        // (Where they said more meanwhile it goes on, and is asked anew.)
        super::end_with(&self.0.files, name, Told::answered(&reply), quest.unread()).map(|_| ())
    }

    /// All that it is told of a new quest.
    fn wanted(&self, quest: &Quest) -> Result<String, Error> {
        let said: Vec<String> = job::sentences(&quest.wants_now()).into_iter().enumerate().map(|(n, words)| format!("{}. {words}", n + 1)).collect();
        let mut task = String::new();
        if !quest.ends.is_empty() {
            task += &format!("They wanted: {}\nThat was done, and is in this quest's folder:\n{}\n\nNow they go on with it. ", quest.wants, quest.ends.iter().map(|end| format!("- {}", end.nutshell)).collect::<Vec<_>>().join("\n"));
        }
        task += &format!("The person wants this, each sentence with its number:\n{}", said.join("\n"));
        let answered = quest.questions.iter().filter_map(|question| Some(format!("- {} {}", question.what, question.answer()?)));
        task += &list("You asked them, and they said:", answered.collect());
        task += &list("Who can do work here:", for_items(&self.0.files, &self.0.toolbox).into_iter().map(|role| format!("- {}: {}", role.name, role.description)).collect());
        if self.0.choices().to_pick().len() > 1 {
            task += &list("The models an item may be done with, by a line `- model: name, why that one` (leave out: the first):", vec![self.0.choices().told(&super::tallies(&self.0.files))]);
        }
        task += &list("What they wanted before:", self.before(quest)?);
        Ok(task)
    }

    /// The last quests that came to something, for one that goes on with what is there.
    fn before(&self, now: &Quest) -> Result<Vec<String>, Error> {
        let long = self.0.watching().long;
        Ok(earlier(&self.0.files, &now.name)?.iter().map(|quest| format!("- {}: \"{}\" It came to: {}", quest.name, short(&quest.wants, long), short(&quest.told.as_ref().map_or("", |told| &told.nutshell), long))).collect())
    }

    /// `asked`: the quest as it was read to it. What the person says after that goes into the job as such.
    fn start(&self, asked: &Quest, refused: Refused) -> Part {
        let (hands, name, wants, read) = (self.0.clone(), asked.name.clone(), asked.wants_now(), asked.unread());
        let is_first = asked.ends.is_empty();
        let start = move |form: &str| {
            let Form { called, goes_on_with, never, mut items, who, others } = form::given(form)?;
            if goes_on_with.is_none() && is_first {
                made_before(&wants, &earlier(&hands.files, &name).map_err(|problem| problem.to_string())?)?;
            }
            let folder = goes_on_with.as_deref().filter(|other| *other != form::NEW).map(|other| quest(&hands.files, other).map(|other| other.folder()).map_err(|_| format!("in: there is no quest {other} before this one"))).transpose()?;
            if job::sentences(&wants).len() == 1 {
                items.iter_mut().filter(|item| item.from.is_empty()).for_each(|item| item.from = vec![1]);
            }
            let items = job::rounds::with_measures(items, 1)?;
            let started = job::start_with(&hands.files, &name, &wants, items, &others, who, &for_items(&hands.files, &hands.toolbox)).and_then(|job| {
                change(&hands.files, &name, |quest| {
                    quest.never.extend(never);
                    quest.called = called.or(quest.called.take());
                    // (One that goes on stays where its files are.)
                    if is_first {
                        quest.folder = folder.or(quest.folder.take());
                    }
                    for (at, later) in quest.later.iter_mut().filter(|later| !later.is_read).enumerate() {
                        if at >= read {
                            job::change(&hands.files, &job.name, |job| job.hear(&later.words, &later.at)).map_err(|problem| problem.to_string())?;
                        }
                        later.is_read = true;
                    }
                    Ok(())
                })?;
                Ok(format!("started, with {} items", job.items.len()))
            });
            started.map_err(|problem| problem.to_string())
        };
        let start = move |form: &str| {
            let came = start(form);
            *refused.lock().unwrap_or_else(PoisonError::into_inner) = came.as_ref().err().cloned();
            came
        };
        tool("start", &format!("Starts the work. {}", form::HOW), &["form"], start)
    }

    fn ask(&self, name: &str) -> Part {
        let (files, name) = (self.0.files.clone(), name.to_string());
        let ask = move |input: &str| {
            let [question, why, answers] = parts(input, "ask(question, why it is needed, <<<\nthe answer you advise: what comes of it\nanother answer: what comes of it\n>>>)")?;
            let answers: Vec<(String, String)> = answers.lines().lines().map(|line| line.trim().trim_start_matches(['-', '*']).trim()).filter(|line| !line.is_empty()).map(|line| line.split_once(':').map_or((line, ""), |(words, to)| (words.trim(), to.trim()))).map(|(words, to)| (words.to_string(), to.to_string())).collect();
            if !(2..=asks::MOST_ANSWERS).contains(&answers.len()) {
                return Err(format!("give two to {} answers, a line for each: they answer with one press", asks::MOST_ANSWERS));
            }
            asks::put(&files, &name, Question::asked(&question.text, &why.text, answers)).map(|_| "asked".to_string()).map_err(|problem| problem.to_string())
        };
        tool("ask", "Asks the person one thing that nobody else can know. A line for each answer they can press, the one you advise first, and after a colon what comes of it.", &["question", "why", "answers"], ask)
    }

    // ── What the person says meanwhile ───────────────────────────────────

    /// What is done and has to change, what is new, and what they want no more. Who is not done has the words
    /// already. Says what came of them.
    async fn sees_to(&self, job: &Job) -> Result<String, Error> {
        let done: Arc<Mutex<Vec<String>>> = Arc::default();
        let ways = vec![self.doubt(job, &done), self.add(job, &done), self.leave(job, &done)];
        // (What it asks waits for the answer, and it is asked again with that: once.)
        let quest = quest(&self.0.files, &job.quest)?;
        let was_asked = quest.questions.len();
        let answers = super::work::answers_since(&quest, job);
        let asks = answers.is_empty().then(|| self.ask(&job.quest));
        let mut record = self.record(&job.quest);
        if let (Part::Artifact(record), Some(ask)) = (&mut record, asks) {
            record.parts.push(ask);
        }
        let parts = vec![record, artifact(JOB, "The work.", ways)];
        let is_asked = { let (files, of) = (self.0.files.clone(), job.quest.clone()); move || super::quest(&files, &of).is_ok_and(|quest| quest.questions.len() > was_asked) };
        // Words that nobody has are an item's, or have a reason; a call for others of them is no answer for these.
        let missing = { let (files, of) = (self.0.files.clone(), job.name.clone()); move || {
            let job = job::job(&files, &of).ok()?;
            let nobody: Vec<String> = job.with_nobody().iter().map(|n| format!("- {}", job.said[n - 1].words)).collect();
            (!nobody.is_empty()).then(|| format!("Nobody has this yet:\n{}\n\nCall job.add or job.doubt for it. If nothing has to be done about it, reply with the reason.", nobody.join("\n")))
        } };
        let is_decided = { let done = done.clone(); move || is_asked() || !done.lock().unwrap_or_else(PoisonError::into_inner).is_empty() };
        let reply = self.turn(&job.quest, &job.name, parts, self.more(job, &answers), is_decided, missing).await?;
        let done = done.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(if done.is_empty() { reply.unwrap_or_default() } else { done.join("; ") })
    }

    fn more(&self, job: &Job, answers: &[String]) -> String {
        let words = job.unread().iter().map(|n| format!("{n}. {}", job.said[n - 1].words)).collect::<Vec<_>>().join("\n");
        let by = self.0.watching();
        let mut task = format!("The person says this now, while the work goes on:\n{words}");
        task += &list("You asked them about it, and they said:", answers.iter().map(|answer| format!("- {answer}")).collect());
        let (open, closed): (Vec<_>, Vec<_>) = job.numbered().filter(|(_, item)| item.parts().is_empty()).partition(|(_, item)| item.is_not_done());
        let line = |(n, item): (usize, &Item)| format!("- Item {}, by {}: {}\n  It is done when: {}", name_of(&job.name, n), item.role, item.what, item.done_when);
        task += &list("Not done yet. Who works on these, and who tries them, has these words already:", open.into_iter().map(line).collect());
        let (knew, closed): (Vec<_>, Vec<_>) = closed.into_iter().partition(|(n, _)| job.news(*n).is_empty());
        task += &list("Done already with these words:", knew.into_iter().map(line).collect());
        task += &list("Done before they said it:", closed.into_iter().map(|(n, item)| format!("{}\n  {}", line((n, item)), seen(item, &by))).collect());
        task += &list("Who can do work here:", for_items(&self.0.files, &self.0.toolbox).into_iter().map(|role| format!("- {}: {}", role.name, role.description)).collect());
        format!("{task}\n\n{}", by.said)
    }

    // ── A sign ───────────────────────────────────────────────────────────

    async fn decides(&self, off: &Off) -> Result<Does, Error> {
        // A server that gives no answer gives none about itself either, and a full prompt has one remedy, as has a round that is over.
        if matches!(off.sign, Sign::NoAnswer | Sign::Full | Sign::MoreThanOne) {
            return Err(Error::Stopped("the first answer is taken".to_string()));
        }
        let decided: Arc<Mutex<Option<Does>>> = Arc::default();
        let decides = |name: &str, about: &str, args: &[&str], read: fn(&str) -> Result<Does, String>| {
            let decided = decided.clone();
            tool(name, about, args, move |input| {
                *decided.lock().unwrap_or_else(PoisonError::into_inner) = Some(read(input)?);
                Ok("done".to_string())
            })
        };
        let is_at_its_end = matches!(off.first, Does::Stop { .. } | Does::AskPerson { .. });
        let mut ways = Vec::new();
        if !is_at_its_end {
            ways.push(decides("nudge", "Tells who works on it this, and it goes on: the fact, and what to look at or do next.", &["words"], |words| filled(words).map(Does::Nudge)));
            ways.push(decides("another", "Someone new in the same role goes on, told only what there is so far.", &[], |_| Ok(Does::NewMember)));
        }
        if !off.is_trying {
            ways.push(decides("split", "Takes the item apart. The form has `- item:` lines, each with from, by and done when.", &["why", "form"], |input| {
                let [why, form] = parts(input, "split(why, <<<\n- item: …\n  - from: 1\n  - by: builder\n  - done when: …\n>>>)")?;
                Ok(Does::Split { parts: form::given(&form.lines())?.items, why: filled(&why.text)? })
            }));
            ways.push(decides("role", "Another role goes on with it.", &["role", "why"], |input| {
                let [role, why] = parts(input, "role(designer, why)")?;
                Ok(Does::Role { role: role.text.trim().to_string(), why: filled(&why.text)? })
            }));
        }
        if self.0.choices().to_pick().len() > 1 {
            ways.push(decides("model", "Another model goes on with it.", &["model", "why"], |input| {
                let [model, why] = parts(input, "model(name, why)")?;
                Ok(Does::Model(Pick { model: model.text.trim().to_string(), why: filled(&why.text)? }))
            }));
        }
        ways.push(decides("stop", "Gives the item up: it is told as not done.", &["why"], |why| filled(why).map(|why| Does::Stop { why })));
        ways.push(decides("ask", "Asks the person whether to try again: only for what they alone can put right.", &["why"], |why| filled(why).map(|why| Does::AskPerson { why })));
        let parts = vec![self.record(&off.quest), artifact(JOB, "The item, and what is done about it. One call ends your turn.", ways)];
        let is_decided = { let decided = decided.clone(); move || decided.lock().unwrap_or_else(PoisonError::into_inner).is_some() };
        self.turn(&off.quest, &off.job, parts, self.off(off)?, is_decided, || None).await?;
        let does = decided.lock().unwrap_or_else(PoisonError::into_inner).take();
        does.ok_or_else(|| Error::Stopped("nothing was decided".to_string()))
    }

    fn off(&self, off: &Off) -> Result<String, Error> {
        let job = job::job(&self.0.files, &off.job)?;
        let item = &job.items[off.item - 1];
        let mut task = format!("Something is off in the work on item {}: {}\nIt is done when: {}\nWho {} it: {}\n\nThe fact: {}", name_of(&off.job, off.item), off.what, item.done_when, if off.is_trying { "tries" } else { "does" }, item.role, off.fact);
        task += &list("The last things called:", off.around.iter().map(|line| format!("- {line}")).collect());
        task += &format!("\n\nThis was answered {} times before on this item. If you decide nothing, this is done: {}", off.times, off.first.words());
        if !off.is_trying {
            task += &list("Who else can do work here:", for_items(&self.0.files, &self.0.toolbox).into_iter().filter(|role| role.name != item.role).map(|role| format!("- {}: {}", role.name, role.description)).collect());
        }
        if self.0.choices().to_pick().len() > 1 {
            task += &list("The models:", vec![off.models.clone()]);
        }
        Ok(format!("{task}\n\n{}", self.0.watching().decide))
    }

    // ── Nothing left to do ───────────────────────────────────────────────

    async fn holds_against_the_words(&self, job: &Job) -> Result<(), Error> {
        let done: Arc<Mutex<Vec<String>>> = Arc::default();
        let ways = vec![self.doubt(job, &done), self.add(job, &done)];
        let parts = vec![self.record(&job.quest), artifact(JOB, "The work.", ways)];
        let is_decided = move || !done.lock().unwrap_or_else(PoisonError::into_inner).is_empty();
        self.turn(&job.quest, &job.name, parts, self.done(job)?, is_decided, || None).await.map(|_| ())
    }

    /// A call that moves the job by one of its rules. What was done is written into `done`.
    fn rule(&self, job: &Job, done: &Arc<Mutex<Vec<String>>>, [name, about]: [&str; 2], args: &[&str], rule: fn(&mut Job, &str) -> Result<String, String>) -> Part {
        let (files, of, done, there) = (self.0.files.clone(), job.name.clone(), done.clone(), for_items(&self.0.files, &self.0.toolbox));
        tool(name, about, args, move |input| {
            let mut did = String::new();
            job::change(&files, &of, |job| {
                did = rule(job, input)?;
                job::can_be_done(&job.items, &job.who, &there)
            }).map_err(|problem| problem.to_string())?;
            done.lock().unwrap_or_else(PoisonError::into_inner).push(did);
            Ok("it is seen to".to_string())
        })
    }

    fn doubt(&self, job: &Job, done: &Arc<Mutex<Vec<String>>>) -> Part {
        self.rule(job, done, ["doubt", "Has an item tried again, this first: what was asked and nobody says they saw."], &["item", "what"], |job, input| {
            let (n, what) = numbered(input, "doubt(1.1, what was not seen)")?;
            // (Whoever has one that is not done was given the words: with that it is seen to.)
            if n.checked_sub(1).and_then(|at| job.items.get(at)).is_some_and(Item::is_not_done) && !job.unread().is_empty() {
                return Ok(format!("who has {} has the words", name_of(&job.name, n)));
            }
            job.doubt(n, &what)?;
            job.put_to(n);
            Ok(format!("{} is tried again: {what}", name_of(&job.name, n)))
        })
    }

    fn add(&self, job: &Job, done: &Arc<Mutex<Vec<String>>>) -> Part {
        self.rule(job, done, ["add", "Adds what no item is about. The form has `- item:` lines, each with from, by and done when."], &["form"], |job, form| {
            let Form { mut items, who, .. } = form::given(form)?;
            // (What is unread is what it is about: a form need not say so.)
            let unread = job.unread();
            items.iter_mut().filter(|item| item.from.is_empty()).for_each(|item| item.from = unread.clone());
            let what: Vec<String> = items.iter().map(|item| item.what.clone()).collect();
            let first = job.items.len() + 1;
            job.who.extend(who);
            job.add(job::rounds::with_measures(items, first)?)?;
            (first..=job.items.len()).for_each(|n| job.put_to(n));
            Ok(format!("it is done anew: {}", what.join(", ")))
        })
    }

    fn leave(&self, job: &Job, done: &Arc<Mutex<Vec<String>>>) -> Part {
        self.rule(job, done, ["leave", "Leaves an item out that is not done: only where they say that they want it no more."], &["item", "why"], |job, input| {
            let (n, why) = numbered(input, "leave(1.2, what they said)")?;
            job.leave(n, &why)?;
            job.put_to(n);
            Ok(format!("{} is left out: {why}", name_of(&job.name, n)))
        })
    }

    fn done(&self, job: &Job) -> Result<String, Error> {
        let said: Vec<String> = job.said.iter().enumerate().map(|(n, sentence)| {
            let why = sentence.no_work.iter().map(|why| format!(" (no item: {why})")).chain(sentence.answer.iter().map(|_| " (answered)".to_string()));
            format!("{}. {}{}", n + 1, sentence.words, why.collect::<String>())
        }).collect();
        let by = self.0.watching();
        let seen = job.numbered().filter(|(_, item)| item.parts().is_empty()).map(|(n, item)| format!("- Item {}, by {}: {}\n  It was done when: {}\n  {}", name_of(&job.name, n), item.role, item.what, item.done_when, seen(item, &by)));
        Ok(format!("The work is done. Hold it against what the person said, wish by wish:\n{}{}\n\n{}", said.join("\n"), list("What was seen:", seen.collect()), by.text))
    }

    // ── One turn ─────────────────────────────────────────────────────────

    fn record(&self, name: &str) -> Part {
        tool::artifact(Some((self.0.files.clone(), name.to_string()))).into()
    }

    /// Asks it once, with these calls. Its reply; none when something was decided by a call, and then the
    /// model is not asked again. `missing`: what is said to a reply that cannot be all, once.
    async fn turn(&self, name: &str, job: &str, parts: Vec<Part>, task: String, is_decided: impl Fn() -> bool + 'static, missing: impl Fn() -> Option<String>) -> Result<Option<String>, Error> {
        let n = quest(&self.0.files, name)?.turns.iter().filter(|turn| turn.role == SUPER_AGENT).count() + 1;
        let at = At { quest: name.to_string(), job: job.to_string(), item: 0, is_trying: false, role: SUPER_AGENT.to_string(), is: SUPER_AGENT.to_string(), chat: format!("{name}.{n}"), copy: None };
        let spec = worker(&self.0.files, &at.chat, SUPER_AGENT, &[])?;
        // It has what its file names of these, at this moment.
        let spec = EngineSpec { tools: spec.tools.into_iter().filter(|tool| parts.iter().any(|part| engine::tool::means(part.name(), tool))).collect(), ..spec };
        let is_decided = std::rc::Rc::new(is_decided);
        let run = async |mut engine: ReactEngine| {
            let looks = is_decided.clone();
            engine.before = Some(Box::new(move || {
                let came = if looks() { Err(Error::Stopped("decided".to_string())) } else { Ok(()) };
                Box::pin(async move { came })
            }));
            let mut came = engine.run(&task).await;
            if let (Ok(_), false, Some(words)) = (&came, is_decided(), missing()) {
                came = engine.run(&words).await;
            }
            if is_decided() { Ok(None) } else { came.map(Some) }
        };
        let long = self.0.watching().long;
        let words = |reply: &Option<String>| reply.as_ref().map_or_else(|| How::Decided.with(""), |reply| How::Said.with(&short(reply, long)));
        self.0.turned(&at, spec, None, parts, run, words).await
    }
}

fn artifact(name: &str, description: &str, parts: Vec<Part>) -> Part {
    Artifact { name: name.into(), description: description.into(), parts, context: None }.into()
}

fn tool(name: &str, description: &str, args: &[&str], call: impl Fn(&str) -> Result<String, String> + Send + Sync + 'static) -> Part {
    Part::Tool(Tool { name: name.into(), description: description.into(), args: args.iter().map(|arg| arg.to_string()).collect(), call: at_once(call) })
}

/// What was seen of an item, by whom, and the last calls that showed it.
fn seen(item: &Item, by: &Watching) -> String {
    match &item.state {
        State::Done { by: who, saw, showed, .. } => format!("Seen by {who}: {saw}{}", showed[showed.len().saturating_sub(by.showed)..].iter().map(|call| format!("\n  By: {}", short(call, by.long))).collect::<String>()),
        State::NotTried { why, .. } => format!("Made, and nobody could try it: {why}"),
        State::Stuck { why } => format!("Not done: {why}"),
        State::Left { why } => format!("Left out, as they wanted: {why}"),
        _ => "Not done.".to_string(),
    }
}

/// `1.2, what`: the item's number, and what is said of it.
fn numbered(input: &str, form: &str) -> Result<(usize, String), String> {
    let [item, what] = parts(input, form)?;
    let n = item.text.trim().rsplit('.').next().and_then(|n| n.parse().ok()).ok_or_else(|| format!("say the item's number first: {form}"))?;
    Ok((n, what.text.trim().to_string()))
}

fn filled(words: &str) -> Result<String, String> {
    let words = words.trim();
    if words.is_empty() { Err("say it in words".to_string()) } else { Ok(words.to_string()) }
}

fn list(title: &str, lines: Vec<String>) -> String {
    if lines.is_empty() { String::new() } else { format!("\n\n{title}\n{}", lines.join("\n")) }
}

/// The quests before this one that came to an end, the last first.
fn earlier(files: &Arc<dyn Store>, now: &str) -> Result<Vec<Quest>, Error> {
    let every = quests(files)?.into_iter().filter(|name| name != now).filter_map(|name| quest(files, &name).ok());
    let mut told: Vec<Quest> = every.filter(|quest| quest.told.is_some()).collect();
    told.sort_by(|one, other| other.began.cmp(&one.began));
    told.truncate(watching(files).before);
    Ok(told)
}

/// A file they name that an earlier quest was about is most likely that one. In a folder of its own
/// nobody would find it, and a second one would be written.
fn made_before(wants: &str, earlier: &[Quest]) -> Result<(), String> {
    let named = files_in(wants);
    match earlier.iter().find_map(|quest| files_in(&quest.wants).into_iter().find(|file| named.contains(file)).map(|file| (file, &quest.name))) {
        Some((file, quest)) => Err(format!("{file} was made in the quest {quest}. To change that one, write the line `- in: {quest}`. When they mean another file, write `- in: {}`", form::NEW)),
        None => Ok(()),
    }
}

/// The words that name a file: `words.py`, `src/a.rs`.
fn files_in(text: &str) -> Vec<&str> {
    let words = text.split_whitespace().map(|word| word.trim_matches(|sign: char| !sign.is_alphanumeric()));
    words.filter(|word| !word.contains(['@', ':']) && word.rsplit_once('.').is_some_and(|(stem, kind)| stem.len() + kind.len() > 2 && !stem.is_empty() && kind.len() < 6 && kind.starts_with(|first: char| first.is_ascii_alphabetic()))).collect()
}

#[cfg(test)]
mod tests;
