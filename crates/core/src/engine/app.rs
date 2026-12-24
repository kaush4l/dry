//! The app's own tools, as an engine's model reaches them.
//!
//! The app has one table of tools (`crates/app/src/tools.rs`): everything a
//! press, a key, the palette and the command line do goes through it. An
//! engine's model has a small table of its own (`declaration.rs`). This
//! file is the door between the two, as the engine sees it: three names.
//!
//! | an engine's file names | its model is offered | a call of it |
//! |------------------------|----------------------|--------------|
//! | `- app` in `## tools`  | `app-tools` and `app-call`: two cards, whatever the app has | lists the app's tools; calls one by its name |
//! | `- app.save-theme`, in `## tools` or a phase's `- tools:` | that one tool's own card, named `app.save-theme` | calls that tool |
//! | neither                | none of them         | refused: there is no such tool |
//!
//! Two cards on purpose: the app has some fifty tools, and each card is
//! sent with every request. A model looks with `app-tools`, then calls
//! with `app-call`; an engine that should have a few at hand names those.
//!
//! The engine decides only whether its file offers the tool. Whether a
//! model may call a tool of the app at all, and whether the person is
//! asked first, is the app's to say, where the call is run (the app's
//! `tools/model.rs`): the engine knows no tool of the app by name.
//!
//! ```text
//!   the model calls app-call { tool: save_theme, with: {..} }
//!        │  the engine: the file offers it ──► Want::Tool(call)
//!        ▼
//!   the app looks the tool up in its own table
//!        ├─ the person's alone ──► Heard::CameBack: refused, in a sentence
//!        ├─ a model's, freely ───► runs ──► Heard::CameBack: the tool's own answer
//!        └─ asks first ──────────► Heard::Asks(what the person is shown) ──► Want::Person(that)
//!                                    ├─ yes ──► Want::Tool(call) again ──► the app runs it now
//!                                    └─ no ───► "The person said no to this call."
//! ```
//!
//! A file writes a tool's name with dashes, as a keys file and a page's
//! call do (`save-theme` for the app's `save_theme`): a name in a file is
//! lower-case letters, digits and dashes. On the wire the dot of
//! `app.save-theme` is two underscores, as a server's tool's is
//! (`wire/names.rs`): `app__save-theme`. So no MCP server can be named
//! `app` (`served.rs` refuses it).
//!
//! A host that is not the app (the terminal program, a test) has no app to
//! call: the two tools here say so, so the tool table and the toolbox
//! still hold the same tools.

use super::card::Card;
use super::declaration::{APP_CALL, APP_TOOLS};
use super::run::Call;
use super::tool::{Folder, Tool};
use crate::machine::Mode;
use crate::ui::keys::as_called;
use serde_json::Value;

/// What an engine's file names to get the two generic tools, and what
/// stands before the dot of a tool named directly: `app.save-theme`.
pub const APP: &str = "app";

/// The tool of the app a name names directly, as the file writes it:
/// `save-theme` for `app.save-theme`. `None` for any other name.
pub fn direct(name: &str) -> Option<&str> {
    name.strip_prefix(APP)?.strip_prefix('.').filter(|tool| !tool.is_empty())
}

/// The name a tool of the app has when an engine names it directly:
/// `app.save-theme` for the app's `save_theme`.
pub fn named(tool: &str) -> String {
    format!("{APP}.{}", tool.replace('_', "-"))
}

/// Whether a call's name is one of the three ways to the app's tools.
pub fn is_one(name: &str) -> bool {
    name == APP_TOOLS.name || name == APP_CALL.name || direct(name).is_some()
}

/// What a call asks of the app.
#[derive(Clone, Debug, PartialEq)]
pub enum Asked {
    /// `app-tools`: list the tools, or those that match `about`.
    List { about: String },
    /// `app-call`, or a tool named directly: call this tool with these values.
    Call { tool: String, with: Value },
}

/// What a call asks of the app, when it is one of the three. The tool is
/// named as the app calls it (`save_theme`). A model writes a tool's name
/// several ways (`app.save-theme`, `save-theme`), and its values as an
/// object or as that object's JSON text; each is read as what it means.
pub fn asked(call: &Call) -> Option<Asked> {
    if call.name == APP_TOOLS.name {
        return Some(Asked::List { about: call.with["about"].as_str().unwrap_or_default().trim().to_string() });
    }
    if call.name == APP_CALL.name {
        let tool = call.with["tool"].as_str().unwrap_or_default().trim();
        let tool = direct(tool).or_else(|| tool.strip_prefix("app__")).unwrap_or(tool);
        return Some(Asked::Call { tool: as_called(tool), with: values(&call.with["with"]) });
    }
    direct(&call.name).map(|tool| Asked::Call { tool: as_called(tool), with: values(&call.with) })
}

/// The values a call gave a tool: none is an empty object, and an object
/// written as JSON text is that object.
fn values(given: &Value) -> Value {
    match given {
        Value::Null => Value::Object(Default::default()),
        Value::String(text) => match serde_json::from_str::<Value>(text) {
            Ok(Value::Object(object)) => Value::Object(object),
            _ => given.clone(),
        },
        other => other.clone(),
    }
}

/// What a host that is not the app answers a call of the app's tools.
const NOT_HERE: &str = "The app's own tools are reached only by an instance the app itself runs: there is no app here to call.";

/// `app-tools`, on a host that is not the app.
pub struct AppTools;

/// `app-call`, on a host that is not the app.
pub struct AppCall;

impl Tool for AppTools {
    fn name(&self) -> &'static str {
        APP_TOOLS.name
    }

    fn card(&self) -> Card {
        // (Its card is the same in every mode; any mode will do.)
        APP_TOOLS.card(Mode::Native)
    }

    fn run(&self, _with: &Value, _folder: &mut dyn Folder) -> Result<String, String> {
        Err(format!("{}: {NOT_HERE}", APP_TOOLS.name))
    }
}

impl Tool for AppCall {
    fn name(&self) -> &'static str {
        APP_CALL.name
    }

    fn card(&self) -> Card {
        APP_CALL.card(Mode::Native)
    }

    fn run(&self, _with: &Value, _folder: &mut dyn Folder) -> Result<String, String> {
        Err(format!("{}: {NOT_HERE}", APP_CALL.name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{Agent, Engine, Heard, MemoryFolder, Request, Run, Toolbox, Turn, Want, declaration, wire};
    use crate::machine::Mode;
    use serde_json::json;

    /// The cards a host of the app offers: the tool table's, and the app's
    /// own `save_theme` and `set_preferences` as it would card them.
    fn offered() -> Vec<Card> {
        let mut cards = declaration::cards(Mode::Native);
        let text = json!({ "type": "object", "properties": { "name": { "type": "string" } }, "required": ["name"] });
        cards.push(Card { name: named("save_theme"), about: "Make a theme.".into(), takes: text.clone(), asks: false });
        cards.push(Card { name: named("set_preferences"), about: "Pick the theme.".into(), takes: json!({ "type": "object", "properties": {} }), asks: false });
        cards
    }

    fn agent(file: &str) -> Agent {
        let engine = Engine::read("designer", file).unwrap_or_else(|problems| panic!("{problems:?}"));
        Agent::new(engine, &offered(), wire::fixture::endpoint("chat")).unwrap()
    }

    fn reply(words: &str, calls: &[(&str, &str, Value)]) -> Heard {
        let calls: Vec<Value> = calls.iter().map(|(id, name, with)| json!({ "id": id, "type": "function", "function": { "name": name, "arguments": with.to_string() } })).collect();
        let body = json!({ "choices": [{ "finish_reason": "stop", "message": { "content": words, "tool_calls": calls } }] });
        Heard::Replied { status: 200, body: body.to_string() }
    }

    fn heard(agent: &Agent, all: Vec<Heard>) -> Run {
        let mut run = Run::new("designer");
        for one in all {
            run = agent.hear(&run, one).unwrap_or_else(|why| panic!("{why}"));
        }
        run
    }

    /// The names of the tools a request offers, as they are sent.
    fn sent(request: &Request) -> Vec<String> {
        request.body["tools"].as_array().into_iter().flatten().map(|tool| tool["function"]["name"].as_str().unwrap().to_string()).collect()
    }

    fn asked_now(agent: &Agent, run: &Run) -> Request {
        match agent.want(run) {
            Want::Model(request) => request,
            other => panic!("{other:?}"),
        }
    }

    fn results(run: &Run) -> Vec<&str> {
        run.turns.iter().filter_map(|turn| match turn {
            Turn::Tool(step) => Some(step.came_back.as_deref().unwrap_or("(not done)")),
            _ => None,
        }).collect()
    }

    const WITH_APP: &str = "Designs.\n\n## tools\n- app\n\n## instructions\nYou design.\n";
    const WITHOUT: &str = "Helps.\n\n## tools\n- read\n\n## instructions\nYou help.\n";
    const DIRECT: &str = "Designs.\n\n## tools\n- read\n- app.save-theme\n- app.save-theme\n\n## instructions\nYou design.\n";

    #[test]
    fn an_engine_that_names_app_gets_the_two_cards_and_no_more() {
        let agent = agent(WITH_APP);
        let names: Vec<&str> = agent.cards.iter().map(|card| card.name.as_str()).collect();
        assert_eq!(names, ["app-tools", "app-call"]);
        assert!(agent.absent.is_empty());
        let run = heard(&agent, vec![Heard::Said("A theme".into())]);
        assert_eq!(sent(&asked_now(&agent, &run)), ["app-tools", "app-call"]);
        // Neither card asks by itself: which tool asks is the app's to say, where the call is run.
        assert!(agent.cards.iter().all(|card| !card.asks));
        // A call of either waits for the host to do it.
        let run = agent.hear(&run, reply("", &[("a", "app-call", json!({ "tool": "set_preferences", "with": { "theme": "Terminal" } }))])).unwrap();
        assert!(matches!(agent.want(&run), Want::Tool(call) if call.name == "app-call"));
    }

    #[test]
    fn an_engine_without_app_in_its_file_gets_neither_card_and_its_calls_of_them_are_refused() {
        let agent = agent(WITHOUT);
        assert_eq!(agent.cards.iter().map(|card| card.name.as_str()).collect::<Vec<&str>>(), ["read"]);
        let calls = [("a", "app-tools", json!({})), ("b", "app-call", json!({ "tool": "save_theme", "with": {} })), ("c", "app__save-theme", json!({ "name": "X" })), ("d", "app.allow-typing", json!({ "answer": "yes" }))];
        let run = heard(&agent, vec![Heard::Said("Go".into()), reply("", &calls)]);
        assert_eq!(results(&run), [
            "There is no tool named app-tools. The tools are: read.",
            "There is no tool named app-call. The tools are: read.",
            "There is no tool named app.save-theme. The tools are: read.",
            "There is no tool named app.allow-typing. The tools are: read.",
        ]);
        // Nothing waits for a host: the model is next.
        assert!(matches!(agent.want(&run), Want::Model(_)));
    }

    #[test]
    fn a_tool_named_directly_has_its_own_card_once_and_travels_with_two_underscores() {
        let agent = agent(DIRECT);
        let names: Vec<&str> = agent.cards.iter().map(|card| card.name.as_str()).collect();
        assert_eq!(names, ["read", "app.save-theme"], "named twice, carded once");
        let run = heard(&agent, vec![Heard::Said("A theme".into())]);
        let request = asked_now(&agent, &run);
        assert_eq!(sent(&request), ["read", "app__save-theme"]);
        assert_eq!(request.body["tools"][1]["function"]["description"], "Make a theme.");
        // It comes back with its dot, and is checked against its own card.
        let run = agent.hear(&run, reply("", &[("a", "app__save-theme", json!({})), ("b", "app__save-theme", json!({ "name": "Forest" })), ("c", "app__set-preferences", json!({}))])).unwrap();
        assert_eq!(results(&run), ["app.save-theme: it needs name.", "(not done)", "There is no tool named app.set-preferences. The tools are: read, app.save-theme."]);
        let Want::Tool(call) = agent.want(&run) else { panic!("{:?}", agent.want(&run)) };
        assert_eq!(asked(&call), Some(Asked::Call { tool: "save_theme".into(), with: json!({ "name": "Forest" }) }));
        // A tool the host does not card is absent, and said so.
        let unknown = "Designs.\n\n## tools\n- app.fly\n\n## instructions\nYou design.\n";
        let agent = self::agent(unknown);
        assert_eq!((agent.cards.len(), agent.absent.clone()), (0, vec!["app.fly".to_string()]));
        let run = heard(&agent, vec![Heard::Said("Go".into()), reply("", &[("a", "app__fly", json!({}))])]);
        assert_eq!(results(&run), ["app.fly is not available on this host."]);
    }

    #[test]
    fn a_phase_offers_the_app_tools_its_line_names() {
        let phased = "Designs in phases.\n\n## tools\n- read\n- app\n- app.set-preferences\n\n## phase: look\n- tools: read, app\nLook.\n\n## phase: make\n- tools: app.save-theme\nMake it.\n\n## phase: rest\nFinish.\n\n## instructions\nYou design.\n";
        let agent = agent(phased);
        let names: Vec<&str> = agent.cards.iter().map(|card| card.name.as_str()).collect();
        assert_eq!(names, ["read", "app-tools", "app-call", "app.set-preferences", "goto-phase", "app.save-theme"]);
        let look = heard(&agent, vec![Heard::Said("Go".into())]);
        assert_eq!(sent(&asked_now(&agent, &look)), ["read", "app-tools", "app-call", "goto-phase"]);
        // A tool a phase does not name is refused there, though the agent has its card.
        let refused = agent.hear(&look, reply("", &[("a", "app__save-theme", json!({ "name": "X" }))])).unwrap();
        assert_eq!(results(&refused), ["app.save-theme is not a tool of the look phase. Its tools are: read, app-tools, app-call, goto-phase."]);
        let make = agent.hear(&look, reply("", &[("a", "goto-phase", json!({ "name": "make" }))])).unwrap();
        assert_eq!(sent(&asked_now(&agent, &make)), ["goto-phase", "app__save-theme"]);
        // A phase with no line has the engine's own (`## tools`), not what only another phase names.
        let rest = agent.hear(&make, reply("", &[("b", "goto-phase", json!({ "name": "rest" }))])).unwrap();
        assert_eq!(sent(&asked_now(&agent, &rest)), ["read", "app-tools", "app-call", "app__set-preferences", "goto-phase"]);
        let refused = agent.hear(&rest, reply("", &[("c", "app__save-theme", json!({ "name": "X" }))])).unwrap();
        assert_eq!(results(&refused).last().copied(), Some("app.save-theme is not a tool of the rest phase. Its tools are: read, app-tools, app-call, app.set-preferences, goto-phase."));
    }

    #[test]
    fn an_engine_file_cannot_name_a_server_app_or_an_app_tool_with_no_name() {
        let server = Engine::read("designer", "Designs.\n\n## tools\n- read\n\n## mcp\n- app: python3 fake.py\n  - tools: save-theme\n\n## instructions\nYou design.\n").unwrap_err();
        assert_eq!(server, ["designer, line 7: `app`: no server can be named app, since `app.<tool>` names one of the app's own tools"]);
        let empty = Engine::read("designer", "Designs.\n\n## tools\n- app.\n\n## instructions\nYou design.\n").unwrap_err();
        assert_eq!(empty, ["designer, line 4: `app.`: a name is lower-case letters, digits and dashes"]);
        let in_a_phase = Engine::read("designer", "Designs.\n\n## tools\n- read\n\n## phase: one\n- tools: read, app.\nLook.\n\n## instructions\nYou design.\n").unwrap_err();
        assert_eq!(in_a_phase, ["designer, line 7: `app.` names no tool; write `app.save-theme`"]);
        let phase = Engine::read("designer", "Designs.\n\n## tools\n- read\n\n## phase: one\n- tools: read, app\nLook.\n\n## instructions\nYou design.\n").unwrap_err();
        assert_eq!(phase, ["designer, line 7: `app` is not in `## tools`; a phase offers only the engine's own tools"]);
    }

    #[test]
    fn a_call_says_what_it_asks_of_the_app_however_the_model_wrote_it() {
        let call = |name: &str, with: Value| Call { id: "a".into(), name: name.into(), with };
        assert_eq!(asked(&call("app-tools", json!({}))), Some(Asked::List { about: String::new() }));
        assert_eq!(asked(&call("app-tools", json!({ "about": " theme " }))), Some(Asked::List { about: "theme".into() }));
        let plain = Asked::Call { tool: "save_theme".into(), with: json!({ "name": "Forest" }) };
        assert_eq!(asked(&call("app-call", json!({ "tool": "save_theme", "with": { "name": "Forest" } }))), Some(plain.clone()));
        // The values as JSON text, and the name with its prefix, either way it travels.
        assert_eq!(asked(&call("app-call", json!({ "tool": "app.save-theme", "with": "{\"name\":\"Forest\"}" }))), Some(plain.clone()));
        assert_eq!(asked(&call("app-call", json!({ "tool": "app__save_theme", "with": { "name": "Forest" } }))), Some(plain.clone()));
        assert_eq!(asked(&call("app-call", json!({ "tool": "save-theme", "with": { "name": "Forest" } }))), Some(plain.clone()));
        assert_eq!(asked(&call("app.save-theme", json!({ "name": "Forest" }))), Some(plain));
        // No values: an empty object, which a tool that takes none is called with.
        assert_eq!(asked(&call("app-call", json!({ "tool": "list_components" }))), Some(Asked::Call { tool: "list_components".into(), with: json!({}) }));
        assert_eq!(asked(&call("read", json!({}))), None);
        assert_eq!(asked(&call("apple.pie", json!({}))), None);
        assert!(is_one("app.save-theme") && is_one("app-call") && is_one("app-tools") && !is_one("app") && !is_one("app.") && !is_one("calc.add"));
    }

    /// The host says a call must be asked about, and what the person is
    /// shown: the run then waits for the person, exactly as for a command.
    #[test]
    fn a_call_the_host_says_asks_waits_for_the_person_shown_what_the_host_said() {
        let agent = agent(WITH_APP);
        let call = json!({ "tool": "save_theme", "with": { "name": "Forest" } });
        let run = heard(&agent, vec![Heard::Said("A theme".into()), reply("", &[("a", "app-call", call.clone())])]);
        let shown = Call { id: String::new(), name: "save_theme".into(), with: json!({ "changes": ["themes/forest/theme: new"], "with": { "name": "Forest" } }) };
        let asking = agent.hear(&run, Heard::Asks(Box::new(shown.clone()))).unwrap();
        // The question is the host's words, under the id of the call it is about.
        let Want::Person(question) = agent.want(&asking) else { panic!("{:?}", agent.want(&asking)) };
        assert_eq!((question.id.as_str(), question.name.as_str(), &question.with), ("a", "save_theme", &shown.with));
        // Neither a result nor a second asking is taken in the answer's place.
        assert!(agent.hear(&asking, Heard::CameBack { words: "made".into(), failed: false }).is_err());
        assert!(agent.hear(&asking, Heard::Asks(Box::new(shown.clone()))).is_err());

        // A yes: the same call waits for the host again, now allowed, and nothing more is asked.
        let yes = agent.hear(&asking, Heard::Allowed(true)).unwrap();
        let Want::Tool(again) = agent.want(&yes) else { panic!("{:?}", agent.want(&yes)) };
        assert_eq!((again.name.as_str(), &again.with), ("app-call", &call));
        assert_eq!(yes.waiting().map(|step| step.allowed), Some(Some(true)));
        // By now it would do something else: they are asked again, and the first yes is no yes to that.
        let other = Call { with: json!({ "changes": ["themes/forest/theme: changed"] }), ..shown.clone() };
        let anew = agent.hear(&yes, Heard::Asks(Box::new(other.clone()))).unwrap();
        assert!(matches!(agent.want(&anew), Want::Person(question) if question.with == other.with));
        assert!(agent.hear(&anew, Heard::CameBack { words: "made".into(), failed: false }).is_err());
        // One that was allowed without the host's asking is not asked about after.
        let mut old = yes.clone();
        old.asking = None;
        assert_eq!(agent.hear(&old, Heard::Asks(Box::new(shown.clone()))).unwrap_err(), "The person already answered about this call.");
        assert!(yes.clone().reopened().asking.is_none());
        let done = agent.hear(&yes, Heard::CameBack { words: "Forest: made".into(), failed: false }).unwrap();
        assert_eq!(results(&done), ["Forest: made"]);
        assert!(done.asking.is_none());

        // A no is the refusal the model reads, and nothing waits for the host.
        let no = agent.hear(&asking, Heard::Allowed(false)).unwrap();
        assert_eq!(results(&no), ["The person said no to this call."]);
        assert!(no.asking.is_none() && matches!(agent.want(&no), Want::Model(_)));

        // Asked only while a call waits for the host; a stop forgets the question.
        assert!(agent.hear(&Run::new("designer"), Heard::Asks(Box::new(shown))).is_err());
        let stopped = agent.hear(&asking, Heard::Stopped).unwrap();
        assert!(stopped.asking.is_none());
        // A run with no question is kept exactly as before there were any.
        assert!(!serde_json::to_string(&run).unwrap().contains("asking"));
        assert_eq!(serde_json::from_str::<Run>(&serde_json::to_string(&asking).unwrap()).unwrap(), asking);
    }

    /// A call of the app's tools that had no result when the app closed
    /// may have run: it is closed, not run a second time.
    #[test]
    fn a_call_of_the_apps_tools_cut_off_by_a_restart_is_not_run_again() {
        let agent = agent(WITH_APP);
        let run = heard(&agent, vec![Heard::Said("Split".into()), reply("", &[("a", "app-call", json!({ "tool": "split_pane", "with": { "way": "right" } }))])]);
        let reopened = run.reopened();
        assert_eq!(results(&reopened), ["Stopped before it answered. It may have run."]);
        assert!(matches!(agent.want(&reopened), Want::Model(_)));
    }

    #[test]
    fn on_a_host_that_is_not_the_app_the_two_tools_say_so() {
        let tools = Toolbox::default().with(AppTools).with(AppCall);
        for name in ["app-tools", "app-call"] {
            let call = Call { id: "a".into(), name: name.into(), with: json!({}) };
            let Heard::CameBack { words, failed } = tools.run(&call, &mut MemoryFolder::default()) else { panic!() };
            assert!(failed && words == format!("{name}: {NOT_HERE}"), "{words}");
        }
    }
}
