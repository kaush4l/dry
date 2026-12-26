//! Shortening a long run, so it still fits in front of the model.
//!
//! ```text
//!   turns:  said  answer  tool  answer  tool │ said
//!                                            │
//!           size > limit ──► ask the model for notes ──► Turn::Notes
//!
//!   the model is now sent:   notes (and what the person still waits for) ──► …
//! ```
//!
//! The model writes the notes itself, from the prompt in
//! `engines/parts/ask-for-notes.md`. Nothing is taken out of the run: the
//! person can still read all of it. Only what the model is sent starts
//! later (`Run::in_view`).
//!
//! An engine's artifacts (`artifact.rs`) are files, not turns: shortening
//! leaves them as they are, the question for notes carries none, and the
//! size counted here is the run's alone.
//!
//! Two things start it: the run passed the limit, when the endpoint's file
//! says what the model `holds`; or the person asked for it. The limit is the
//! engine's own, in its file's `## request` (`Limits`).

use super::run::{Run, Turn};
use super::{Agent, phase};
use crate::ui::outline::Section;
use serde::{Deserialize, Serialize};
use std::ops::RangeInclusive;

/// What the model is told to do: write the notes.
const ASK_FOR_NOTES: &str = include_str!("../../../../engines/parts/ask-for-notes.md");

/// How many bytes of text count as one token, where the server has not
/// counted. Low on purpose (English is nearer 4), so a guess is too big
/// rather than too small.
const BYTES_IN_A_TOKEN: u64 = 3;

/// What an engine's file may say under `## request`, in the words the
/// chat's own file has for the same (`cycles/request.md`). A line left out
/// is as here.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Limits {
    /// `shorten-at`: how full the model may get, in percent of what it
    /// holds, before the run is shortened.
    pub shorten_at: u32,
    /// `long`: the most of one tool's result that goes with the question
    /// for notes, when the run no longer fits whole.
    pub long: u32,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits { shorten_at: 75, long: 2000 }
    }
}

impl Limits {
    pub(super) fn are_as_built_in(&self) -> bool {
        *self == Limits::default()
    }

    pub(super) fn read(name: &str, section: &Section, problems: &mut Vec<String>) -> Limits {
        let mut limits = Limits::default();
        for line in &section.lines {
            let (number, range): (&mut u32, RangeInclusive<u32>) = match line.key.as_str() {
                "shorten-at" => (&mut limits.shorten_at, 50..=95),
                "long" => (&mut limits.long, 100..=20_000),
                other => {
                    problems.push(format!("{name}, line {}: `{other}` is not something a request has (shorten-at, long)", line.number));
                    continue;
                }
            };
            match line.value.as_deref().unwrap_or_default().parse() {
                Ok(given) if range.contains(&given) => *number = given,
                _ => problems.push(format!("{name}, line {}: `{}` is a whole number from {} to {}", line.number, line.key, range.start(), range.end())),
            }
        }
        limits
    }
}

impl Agent {
    /// About how many tokens the model would be sent now. The server's own
    /// count for the newest answer, and a guess for what came after it.
    pub fn size(&self, run: &Run) -> u64 {
        let view = run.in_view();
        // (`enumerate().rev()`: each turn with its place, from the newest back.)
        for (at, turn) in view.iter().enumerate().rev() {
            if let Turn::Model(answer) = turn
                && let Some(used) = answer.used
            {
                return used.read + used.wrote + guessed(&view[at + 1..]);
            }
        }
        let phases = &self.engine.phases;
        let phase = phase::section(phases, phase::now(phases, &run.turns)).len();
        let prompt = self.engine.instructions.len() + phase + serde_json::to_string(&self.cards).map_or(0, |cards| cards.len());
        prompt as u64 / BYTES_IN_A_TOKEN + guessed(view)
    }

    /// How full the model is with this run, in percent of what it holds.
    /// `None` when the endpoint's file does not say what that is.
    pub fn full(&self, run: &Run) -> Option<u64> {
        let holds = u64::from(self.endpoint.holds?);
        Some(self.size(run) * 100 / holds)
    }

    /// Whether the run is shortened before the model is asked again.
    pub(super) fn too_long(&self, run: &Run) -> bool {
        let Some(holds) = self.endpoint.holds.filter(|_| !self.engine.has_its_own()) else { return false };
        // The engine's share of what it holds, and always room for one answer.
        let share = u64::from(holds) * u64::from(self.engine.request.shorten_at) / 100;
        let limit = share.min(u64::from(holds.saturating_sub(self.endpoint.limit)));
        can_shorten(run) && self.size(run) > limit
    }

    /// The turns that go with the question for notes: all the model was
    /// sent so far, then the question. Sent as they are, a server that kept
    /// them from the last request need not read them again. Only when they
    /// no longer fit is each tool's result cut short.
    pub(super) fn turns_for_notes(&self, run: &Run) -> Vec<Turn> {
        let mut turns = run.in_view().to_vec();
        let fits = match self.endpoint.holds {
            Some(holds) => self.size(run) + u64::from(self.endpoint.limit) < u64::from(holds),
            None => true,
        };
        if !fits {
            for turn in &mut turns {
                if let Turn::Tool(step) = turn
                    && let Some(words) = &step.came_back
                {
                    step.came_back = Some(cut_to(words, self.engine.request.long as usize));
                }
            }
        }
        turns.push(Turn::Person { words: ASK_FOR_NOTES.trim().to_string() });
        turns
    }
}

/// Whether there is anything to shorten: the model has answered since the
/// newest notes. Without this, notes that are long themselves would be
/// shortened again and again.
pub(super) fn can_shorten(run: &Run) -> bool {
    run.in_view().iter().any(|turn| matches!(turn, Turn::Model(_)))
}

/// Everything the person said since the model's last reply (an answer that
/// asks for no tool), oldest first; nothing when it has replied to all. Words
/// carried in older notes count: they were not replied to either.
pub(super) fn not_replied_to(run: &Run) -> String {
    let mut said: Vec<&str> = Vec::new();
    for turn in run.in_view().iter().rev() {
        match turn {
            Turn::Person { words } => said.push(words),
            Turn::Notes(notes) if !notes.asked.is_empty() => said.push(&notes.asked),
            Turn::Model(answer) if answer.calls.is_empty() => break,
            Turn::Model(_) | Turn::Tool(_) | Turn::Notes(_) => {}
        }
    }
    said.reverse();
    said.join("\n\n")
}

/// The first bytes of a text, cut between two characters, saying it was cut.
fn cut_to(words: &str, most: usize) -> String {
    if words.len() <= most {
        return words.to_string();
    }
    // (`floor_char_boundary`: the nearest place at or before `most` that is
    // not in the middle of a character.)
    format!("{}\n[The rest is left out here.]", &words[..words.floor_char_boundary(most)])
}

/// A guess at the tokens in some turns, from their length as JSON.
fn guessed(turns: &[Turn]) -> u64 {
    let mut bytes = 0;
    for turn in turns {
        bytes += serde_json::to_string(turn).map_or(0, |json| json.len());
    }
    bytes as u64 / BYTES_IN_A_TOKEN
}

#[cfg(test)]
mod tests {
    use super::super::{Answer, Card, Engine, Heard, Notes, Takes, Toolbox, Used, Want, wire};
    use super::*;
    use serde_json::json;

    const HELPER: &str = "Helps.\n\n## tools\n- read\n\n## instructions\nYou are the helper.\n";

    /// An agent whose model holds 1000 tokens and answers with up to 256:
    /// its limit is 744, what is left beside one answer.
    fn agent(holds: Option<u32>) -> Agent {
        let mut endpoint = wire::fixture::endpoint("chat");
        endpoint.holds = holds;
        Agent::new(Engine::read("helper", HELPER).unwrap(), &Toolbox::of_files().cards(), endpoint).unwrap()
    }

    fn reply(words: &str, read: u64, calls: serde_json::Value) -> Heard {
        let body = json!({ "choices": [{ "finish_reason": "stop", "message": { "content": words, "tool_calls": calls } }],
            "usage": { "prompt_tokens": read, "completion_tokens": 10 } });
        Heard::Replied { status: 200, body: body.to_string() }
    }

    fn a_read() -> serde_json::Value {
        json!([{ "id": "a", "function": { "name": "read", "arguments": "{\"path\":\"a\"}" } }])
    }

    fn hear_all(agent: &Agent, all: Vec<Heard>) -> Run {
        hear_all_on(agent, Run::new("helper"), all)
    }

    fn hear_all_on(agent: &Agent, mut run: Run, all: Vec<Heard>) -> Run {
        for one in all {
            run = agent.hear(&run, one).unwrap();
        }
        run
    }

    /// The words of the last message a request sends.
    fn last_sent(agent: &Agent, run: &Run) -> String {
        let Want::Model(request) = agent.want(run) else { panic!("the model is not asked") };
        request.body["messages"].as_array().unwrap().last().unwrap()["content"].as_str().unwrap().to_string()
    }

    #[test]
    fn a_run_past_the_limit_asks_for_notes_and_carries_on_from_them() {
        let agent = agent(Some(1000));
        let run = hear_all(&agent, vec![Heard::Said("Count to a million".into()), reply("", 800, a_read()), Heard::CameBack { words: "1".into(), failed: false }]);
        assert!(last_sent(&agent, &run).starts_with("This conversation has grown long"));
        let run = agent.hear(&run, reply("I was at one.", 900, json!([]))).unwrap();
        let Some(Turn::Notes(notes)) = run.turns.last() else { panic!("{run:?}") };
        assert_eq!((notes.words.as_str(), notes.asked.as_str()), ("I was at one.", "Count to a million"));
        // The whole run is still there; the model is sent the prompt and the notes.
        assert_eq!(run.turns.len(), 4);
        let Want::Model(request) = agent.want(&run) else { panic!() };
        assert_eq!(request.body["messages"].as_array().unwrap().len(), 2);
        let told = last_sent(&agent, &run);
        assert!(told.contains("I was at one.") && told.ends_with("Count to a million"), "{told}");
        assert_eq!(run.used(), Used { read: 1700, wrote: 20 });
    }

    #[test]
    fn a_run_below_the_limit_or_with_no_limit_known_is_not_shortened() {
        let told = vec![Heard::Said("Hi".into()), reply("Hello.", 700, json!([])), Heard::Said("And?".into())];
        assert_eq!(last_sent(&agent(Some(1000)), &hear_all(&agent(Some(1000)), told)), "And?");
        let told = vec![Heard::Said("Hi".into()), reply("Hello.", 70_000, json!([])), Heard::Said("And?".into())];
        assert_eq!(last_sent(&agent(None), &hear_all(&agent(None), told)), "And?");
    }

    /// Notes longer than the limit are used as they are: shortening them
    /// again would never end.
    #[test]
    fn notes_that_are_long_themselves_are_not_shortened_again() {
        let agent = agent(Some(1000));
        let mut run = hear_all(&agent, vec![Heard::Said("Go".into()), reply("", 800, a_read()), Heard::CameBack { words: "1".into(), failed: false }]);
        run = agent.hear(&run, reply(&"long ".repeat(2000), 900, json!([]))).unwrap();
        assert!(agent.size(&run) > 1000);
        assert!(last_sent(&agent, &run).ends_with("Go"));
    }

    #[test]
    fn the_person_can_ask_and_then_the_run_waits_for_them_again() {
        let agent = agent(None);
        let run = hear_all(&agent, vec![Heard::Said("Hi".into())]);
        assert!(agent.hear(&run, Heard::Shorten).unwrap_err().contains("nothing to shorten"));
        let run = agent.hear(&run, reply("Hello.", 20, json!([]))).unwrap();
        let run = agent.hear(&run, Heard::Shorten).unwrap();
        assert!(last_sent(&agent, &run).starts_with("This conversation has grown long"));
        let run = agent.hear(&run, reply("They said hi.", 30, json!([]))).unwrap();
        // The person had their answer, so nothing is asked of the model now.
        assert_eq!(agent.want(&run), Want::Nothing);
        assert_eq!(run.reply(), Some("Hello."));
        let Some(Turn::Notes(notes)) = run.turns.last() else { panic!() };
        assert_eq!(notes.asked, "");
        let run = agent.hear(&run, Heard::Said("Go on".into())).unwrap();
        assert_eq!(last_sent(&agent, &run), "Go on");
    }

    /// The model may ask for a tool though it was told not to: its words
    /// are the notes, and the call is not done.
    #[test]
    fn a_tool_asked_for_beside_the_notes_is_not_run() {
        let agent = agent(None);
        let run = hear_all(&agent, vec![Heard::Said("Hi".into()), reply("Hello.", 20, json!([])), Heard::Shorten]);
        let noted = agent.hear(&run, reply("They said hi.", 30, a_read())).unwrap();
        assert_eq!(agent.want(&noted), Want::Nothing);
        assert!(agent.hear(&run, reply("", 30, a_read())).unwrap_err().contains("no notes"));
    }

    /// Every order of five things that can happen to a run, on the API with
    /// the strictest rules: the user speaks first, sides take turns, each
    /// call has its result, and nothing is blank. And the model always has
    /// in front of it all the person said since its last reply.
    #[test]
    fn in_whatever_order_things_happen_the_request_stays_whole() {
        let mut agent = agent(Some(1000));
        agent.endpoint = wire::fixture::endpoint("messages");
        agent.endpoint.holds = Some(1000);
        try_all_orders(&agent, &Run::new("helper"), &[], 5);
    }

    /// Give `run` each thing that can happen, then each again after it,
    /// `more` deep. `said`: the person's words the model has not replied to.
    fn try_all_orders(agent: &Agent, run: &Run, said: &[String], more: usize) {
        if let Want::Model(request) = agent.want(run) {
            keeps_the_rules(&request.body, said);
        }
        if more == 0 {
            return;
        }
        let blocks = |blocks: serde_json::Value| Heard::Replied {
            status: 200,
            body: json!({ "content": blocks, "stop_reason": "end_turn", "usage": { "input_tokens": 900, "output_tokens": 10 } }).to_string(),
        };
        let words = format!("wish {more}.");
        let call = json!({ "type": "tool_use", "id": "a", "name": "read", "input": { "path": "a" } });
        let happens = [
            Heard::Said(words.clone()),
            blocks(json!([{ "type": "text", "text": "Done." }])),
            blocks(json!([{ "type": "text", "text": "\n" }, call, call])),
            Heard::CameBack { words: "1".into(), failed: false },
            Heard::Shorten,
            Heard::Stopped,
            Heard::Replied { status: 500, body: "down".into() },
        ];
        for heard in happens {
            let Ok(next) = agent.hear(run, heard.clone()) else { continue };
            let mut said = said.to_vec();
            if matches!(heard, Heard::Said(_)) {
                said.push(words.clone());
            }
            if matches!(next.turns.last(), Some(Turn::Model(answer)) if answer.calls.is_empty()) {
                said.clear();
            }
            try_all_orders(agent, &next.reopened(), &said, more - 1);
        }
    }

    fn keeps_the_rules(body: &serde_json::Value, said: &[String]) {
        let messages = body["messages"].as_array().unwrap();
        let mut open: Vec<&str> = Vec::new();
        for (at, message) in messages.iter().enumerate() {
            assert_eq!(message["role"], if at % 2 == 0 { "user" } else { "assistant" }, "{body}");
            let blocks = message["content"].as_array().unwrap();
            assert!(!blocks.is_empty(), "{body}");
            for block in blocks {
                match block["type"].as_str().unwrap() {
                    "tool_use" => open.push(block["id"].as_str().unwrap()),
                    "tool_result" => {
                        let at = open.iter().position(|id| block["tool_use_id"] == *id);
                        open.remove(at.unwrap_or_else(|| panic!("a result with no call: {body}")));
                    }
                    _ => assert!(!block["text"].as_str().unwrap().trim().is_empty(), "{body}"),
                }
            }
            assert!(at % 2 == 1 || open.is_empty(), "a call with no result: {body}");
        }
        assert_eq!(messages.len() % 2, 1, "the user speaks last: {body}");
        for words in said {
            assert!(body.to_string().contains(words), "{words} is lost: {body}");
        }
    }

    #[test]
    fn a_stop_gives_up_the_shortening() {
        let agent = agent(None);
        let run = hear_all(&agent, vec![Heard::Said("Hi".into()), reply("Hello.", 20, json!([])), Heard::Shorten, Heard::Stopped, Heard::Said("Go on".into())]);
        assert_eq!(last_sent(&agent, &run), "Go on");
    }

    #[test]
    fn what_no_longer_fits_goes_with_its_results_cut_short() {
        let agent = agent(Some(1000));
        let run = hear_all(&agent, vec![Heard::Said("Go".into()), reply("", 100, a_read()), Heard::CameBack { words: "x".repeat(9000), failed: false }]);
        let Want::Model(request) = agent.want(&run) else { panic!() };
        let result = request.body["messages"][3]["content"].as_str().unwrap();
        assert!(result.len() < 2200, "{}", result.len());
    }

    /// `## request` in the engine's file, by the same run as above.
    #[test]
    fn an_engines_file_says_when_it_is_shortened_and_how_much_of_a_result_stays() {
        let with = |request: &str| {
            let mut agent = agent(Some(1000));
            agent.engine = Engine::read("helper", &HELPER.replace("## instructions", &format!("## request\n{request}\n## instructions"))).unwrap();
            agent
        };
        let told = vec![Heard::Said("Hi".into()), reply("Hello.", 600, json!([])), Heard::Said("And?".into())];
        for (agent, is_shortened) in [(agent(Some(1000)), false), (with("- long: 500\n"), false), (with("- shorten-at: 60\n"), true)] {
            assert_eq!(last_sent(&agent, &hear_all(&agent, told.clone())) != "And?", is_shortened);
        }
        let agent = with("- long: 500\n");
        let run = hear_all(&agent, vec![Heard::Said("Go".into()), reply("", 100, a_read()), Heard::CameBack { words: "x".repeat(9000), failed: false }]);
        let Want::Model(request) = agent.want(&run) else { panic!() };
        assert_eq!(request.body["messages"][3]["content"].as_str().unwrap().matches('x').count(), 500);
    }

    #[test]
    fn a_number_out_of_its_range_and_a_line_that_is_none_are_named_with_their_line() {
        let problems = Engine::read("helper", "Helps.\n\n## request\n- shorten-at: 99\n- long\n- steps: 5\n\n## instructions\nYou help.\n").unwrap_err();
        assert_eq!(problems, [
            "helper, line 4: `shorten-at` is a whole number from 50 to 95",
            "helper, line 5: `long` is a whole number from 100 to 20000",
            "helper, line 6: `steps` is not something a request has (shorten-at, long)",
        ]);
        let left_out = Engine::read("helper", HELPER).unwrap();
        assert_eq!(left_out.request, Limits { shorten_at: 75, long: 2000 });
        assert!(!serde_json::to_string(&left_out).unwrap().contains("request"), "one kept before is read as it was");
    }

    /// Words said while the model was thinking, or between two tools, are as
    /// much unanswered as the last ones.
    #[test]
    fn everything_the_person_said_since_the_last_reply_is_kept_word_for_word() {
        let agent = agent(Some(1000));
        let run = hear_all(&agent, vec![
            Heard::Said("Hi".into()), reply("Hello.", 20, json!([])),
            Heard::Said("Build it".into()), Heard::Said("with tabs".into()), reply("", 800, a_read()),
            Heard::CameBack { words: "1".into(), failed: false }, Heard::Said("and no emoji".into()), reply("I was at one.", 900, json!([])),
        ]);
        let Some(Turn::Notes(notes)) = run.turns.last() else { panic!("{run:?}") };
        assert_eq!(notes.asked, "Build it\n\nwith tabs\n\nand no emoji");
        // Shortened once more before a reply, with more said: still all there.
        let run = hear_all_on(&agent, run, vec![reply("", 800, a_read()), Heard::CameBack { words: "2".into(), failed: false }, Heard::Said("Hurry".into()), reply("At two.", 900, json!([]))]);
        let Some(Turn::Notes(notes)) = run.turns.last() else { panic!("{run:?}") };
        assert_eq!(notes.asked, "Build it\n\nwith tabs\n\nand no emoji\n\nHurry");
    }

    #[test]
    fn a_second_shortening_keeps_what_was_asked_before_the_first() {
        let mut run = Run::new("helper");
        run.turns.push(Turn::Notes(Notes { words: "one".into(), asked: "Build it".into(), used: None }));
        let call = super::super::Call { id: "a".into(), name: "read".into(), with: json!({}) };
        run.turns.push(Turn::Model(Answer { words: "on it".into(), calls: vec![call.clone()], ..Answer::default() }));
        run.turns.push(Turn::Tool(super::super::Step { call, allowed: None, came_back: Some("1".into()), failed: false }));
        assert_eq!(not_replied_to(&run), "Build it");
        run.turns.push(Turn::Model(Answer { words: "built".into(), ..Answer::default() }));
        assert_eq!(not_replied_to(&run), "");
    }

    /// A card of text takes part in the guess, so a run with no count yet is
    /// not taken for an empty one.
    #[test]
    fn without_a_count_the_size_is_guessed_from_everything_sent() {
        let mut agent = agent(Some(1000));
        let run = hear_all(&agent, vec![Heard::Said("Hi".into())]);
        let before = agent.size(&run);
        agent.cards.push(Card::of_text("shell", &"Runs. ".repeat(100), &[Takes { name: "command", about: "It", required: true }]));
        assert!(agent.size(&run) > before + 190);
        assert_eq!(agent.full(&run), Some(agent.size(&run) / 10));
    }
}
