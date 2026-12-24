//! Place: where the chat's agents work, as the person chose it for all of them. An agent's own file may
//! say otherwise of itself (`place: computer`, the Agents page). What is done there is `sessions/work.rs`.
//!
//! ```text
//!   Settings ─► agents-work (ui/objects) ─► set_agents_work ─► agents-work.json ─► machines() ─► the prompts
//!                                          (tools/may.rs: a model's call is refused)    └► asks: a yes before a command?
//! ```
//!
//! The document is in the app's state, which is closed to an agent's files on this computer and is not
//! in the sandbox at all. One that cannot be read lets nothing run here: the sandbox is used, and why is
//! said.

use dry_core::ui::{Language, Word, word};
use chat::{Machine, Machines};
use dry_core::{Record, plain};
use serde::{Deserialize, Serialize};

use crate::host;
use crate::store::Store;

/// Where the choice is kept.
pub const WISH: &str = "agents-work.json";

/// The agents' folders on this computer are in here until the person names another.
const HOME: &str = "~/dry";

/// When a command on this computer waits for the person's yes. It has all their rights, so this is the
/// only guard it has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Asks {
    #[default]
    EveryCommand,
    /// The first yes holds until the request has ended, for the team that works on it too.
    OnceARequest,
    Never,
}

impl Asks {
    pub const EVERY: [(Asks, &str, Word); 3] = [
        (Asks::EveryCommand, "every command", word::PLACES_EVERY_COMMAND),
        (Asks::OnceARequest, "once a request", word::PLACES_ONCE_A_REQUEST),
        (Asks::Never, "never", word::PLACES_NEVER),
    ];

    pub fn name(self) -> &'static str {
        Asks::EVERY.iter().find(|(one, ..)| *one == self).map_or("every command", |(_, name, _)| name)
    }

    fn named(name: &str) -> Result<Asks, String> {
        let found = Asks::EVERY.iter().find(|(_, one, _)| plain(one) == plain(name));
        found.map(|(one, ..)| *one).ok_or_else(|| format!("{name:?}: a command asks first {}", Asks::EVERY.map(|(_, name, _)| name).join(", ")))
    }
}

/// What the person chose. Plain data, kept as `WISH`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Wish {
    /// `sandbox` or `computer`.
    pub place: String,
    pub asks: Asks,
    /// The folder on this computer that each agent's own folder is in.
    pub home: String,
    /// Agents that work elsewhere may ask the person for this computer, by `env.create`. Each time it is
    /// asked about all the same.
    pub agents_may_ask: bool,
}

impl Wish {
    /// Whether an agent may ask for this computer: the person let them, or chose it for all.
    pub fn may_ask(&self) -> bool {
        self.agents_may_ask || self.place == Machine::Computer.name()
    }
}

impl Default for Wish {
    fn default() -> Wish {
        Wish { place: Machine::default().name().into(), asks: Asks::default(), home: HOME.into(), agents_may_ask: false }
    }
}

pub fn wish(store: &dyn Store) -> Result<Wish, String> {
    let Some(bytes) = store.read_bytes(WISH)? else { return Ok(Wish::default()) };
    serde_json::from_slice(&bytes).map_err(|problem| format!("{WISH}, where the agents work, cannot be read: {problem}"))
}

/// Change what is given and keep the rest; or refuse it, and keep all.
pub fn set(store: &dyn Store, place: Option<&str>, asks: Option<&str>, home: Option<&str>, agents_may_ask: Option<&str>) -> Result<String, String> {
    let mut wish = wish(store).unwrap_or_default();
    if let Some(home) = home {
        let home = home.trim();
        wish.home = if home.is_empty() { HOME.into() } else { home.into() };
        host::computers_home(&wish.home)?;
    }
    if let Some(asks) = asks {
        wish.asks = Asks::named(asks)?;
    }
    if let Some(answer) = agents_may_ask {
        wish.agents_may_ask = match plain(answer).as_str() {
            "on" => true,
            "off" => false,
            _ => return Err(format!("{answer:?}: whether agents may ask for this computer is on or off")),
        };
    }
    if let Some(place) = place {
        let machine = Machine::named(&plain(place)).map_err(|_| format!("{place:?}: agents work in a sandbox or on the computer"))?;
        machines_of(&wish).known(machine).clone()?;
        wish.place = machine.name().into();
    }
    let bytes = serde_json::to_vec_pretty(&wish).map_err(|problem| problem.to_string())?;
    store.write_bytes(WISH, &bytes)?;
    Ok(said(&wish))
}

fn said(wish: &Wish) -> String {
    let asks = match wish.asks {
        Asks::EveryCommand => "each command there waits for the person's yes",
        Asks::OnceARequest => "the first command of a request waits for the person's yes",
        Asks::Never => "commands there run without asking",
    };
    let may = if wish.may_ask() { "may" } else { "may not" };
    format!("agents work in: {}; on the computer their folders are in {}, and {asks}; one that works elsewhere {may} ask for it", wish.place, wish.home)
}

/// The machines there are for the agents, as the chat is told of them (`Desk::works_in`).
pub fn machines(store: &dyn Store) -> Machines {
    match wish(store) {
        Ok(wish) => machines_of(&wish),
        Err(problem) => Machines { computer: Err(problem), ..machines_of(&Wish::default()) },
    }
}

fn machines_of(wish: &Wish) -> Machines {
    Machines { chosen: Machine::named(&wish.place).unwrap_or_default(), sandbox: host::sandbox(), computer: host::computer(&wish.home), asks: wish.asks != Asks::Never }
}

/// The card of the page Permissions. Where agents cannot work on this computer there is nothing to pick:
/// it has no heading, and is not shown.
pub fn card(wish: &Wish, language: &Language) -> Record {
    card_where(wish, host::CANNOT_USE_THIS_COMPUTER.is_none(), language)
}

pub fn card_where(wish: &Wish, is_possible: bool, language: &Language) -> Record {
    let heading = is_possible.then_some(("heading", language.say(word::PLACES_HEADING)));
    let values = [("place", wish.place.as_str()), ("asks", wish.asks.name()), ("home", wish.home.as_str()), ("agents-may-ask", if wish.agents_may_ask { "on" } else { "off" })];
    Record { id: "agents-work".into(), values: heading.into_iter().chain(values).map(|(name, words)| (name.to_string(), words.to_string())).collect() }
}

/// The places there are in this build, each with why it would not do.
pub fn choices(language: &Language) -> Vec<Record> {
    let machines = machines_of(&Wish::default());
    let is_here = |machine: &Machine| machines.known(*machine).is_ok();
    Machine::EVERY.into_iter().filter(is_here).map(|machine| named(machine.name(), language.say(about(machine)))).collect()
}

fn about(machine: Machine) -> Word {
    match machine {
        Machine::Sandbox => word::PLACES_SANDBOX,
        Machine::Computer => word::PLACES_COMPUTER,
    }
}

pub fn asks_choices(language: &Language) -> Vec<Record> {
    Asks::EVERY.iter().map(|(_, name, about)| named(name, language.say(*about))).collect()
}

fn named(name: &str, about: &str) -> Record {
    Record { id: plain(name), values: vec![("name".into(), name.into()), ("about".into(), about.into())] }
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use dry_core::ui::LANGUAGES;
    use super::*;
    use crate::store::Database;

    #[test]
    fn until_the_person_chooses_agents_work_in_the_sandbox_and_every_command_here_asks() {
        let store = Database::in_memory();
        assert_eq!((machines(&store).chosen, wish(&store).unwrap().asks), (Machine::Sandbox, Asks::EveryCommand));
    }

    #[test]
    fn what_is_given_changes_and_the_rest_stays() {
        let store = Database::in_memory();
        set(&store, Some("computer"), None, None, None).unwrap();
        set(&store, None, Some("once a request"), None, None).unwrap();
        let said = set(&store, None, None, Some("~/agents"), None).unwrap();
        assert_eq!(wish(&store).unwrap(), Wish { place: "computer".into(), asks: Asks::OnceARequest, home: "~/agents".into(), agents_may_ask: false });
        assert_eq!(said, "agents work in: computer; on the computer their folders are in ~/agents, and the first command of a request waits for the person's yes; one that works elsewhere may ask for it");
        let machines = machines(&store);
        assert_eq!(machines.chosen, Machine::Computer);
        assert!(machines.computer.unwrap().home.ends_with("/agents"));
        set(&store, None, None, Some("  "), None).unwrap();
        assert_eq!(wish(&store).unwrap().home, "~/dry", "an emptied box is the app's own again");
    }

    #[test]
    fn a_choice_that_is_none_is_refused_and_nothing_changes() {
        let store = Database::in_memory();
        assert!(set(&store, Some("moon"), None, None, None).unwrap_err().contains("in a sandbox or on the computer"));
        assert!(set(&store, None, Some("sometimes"), None, None).unwrap_err().contains("every command, once a request, never"));
        for home in ["/", "notes", "~/../..", "/tmp/../etc"] {
            assert!(set(&store, None, None, Some(home), None).is_err(), "{home}");
        }
        assert_eq!(wish(&store).unwrap(), Wish::default());
    }

    #[test]
    fn an_agent_may_ask_for_this_computer_only_where_the_person_let_it_or_chose_it_for_all() {
        let store = Database::in_memory();
        assert!(!wish(&store).unwrap().may_ask());
        assert!(set(&store, None, None, None, Some("perhaps")).is_err());
        assert!(set(&store, None, None, None, Some("on")).unwrap().ends_with("one that works elsewhere may ask for it"));
        assert!(wish(&store).unwrap().may_ask());
        set(&store, Some("computer"), None, None, Some("off")).unwrap();
        assert!(wish(&store).unwrap().may_ask());
        // A state from before there was this choice.
        store.write_bytes(WISH, br#"{"place":"sandbox","asks":"never","home":"~/dry"}"#).unwrap();
        assert!(!wish(&store).unwrap().may_ask());
    }

    #[test]
    fn a_choice_that_cannot_be_read_lets_nothing_run_on_this_computer() {
        let store = Database::in_memory();
        store.write_bytes(WISH, br#"{"place":"computer","asks":"seldom"}"#).unwrap();
        let machines = machines(&store);
        assert_eq!(machines.chosen, Machine::Sandbox);
        assert!(machines.computer.unwrap_err().contains("agents-work.json"));
    }

    #[test]
    fn the_settings_say_what_never_risks_right_beside_the_choice() {
        let page = dry_core::ui::shipped_text("components", "agents-work-card").unwrap();
        let row = page.split("  - setting: ").find(|row| row.contains("agents-work.asks")).unwrap();
        assert!(row.contains("- about: {agents-work-card.about-asks}"), "{row}");
        let about = dry_core::ui::LANGUAGES[0].say(dry_core::ui::word::AGENTS_WORK_CARD_ABOUT_ASKS);
        assert!(about.contains("With never, an agent may delete, send or install anything of yours"), "{about}");
        assert!(asks_choices(&LANGUAGES[0]).iter().any(|choice| choice.words("name").to_string() == "never" && choice.words("about").contains("deletes, sends or installs")));
    }
}

/// In a browser page. (`wasm_bindgen_test`: run by `cargo test-browser`.)
#[cfg(all(test, target_family = "wasm"))]
mod page_tests {
    use super::*;

    #[wasm_bindgen_test::wasm_bindgen_test]
    fn a_page_has_no_computer_to_work_on_and_says_so() {
        let store = crate::store::Database::in_memory();
        assert!(set(&store, Some("computer"), None, None, None).unwrap_err().contains("starts no programs on your computer"));
        let machines = machines(&store);
        assert!(machines.computer.unwrap_err().contains("starts no programs on your computer"));
        assert_eq!((machines.chosen, machines.sandbox.is_ok()), (Machine::Sandbox, true));
        assert_eq!(choices(&dry_core::ui::LANGUAGES[0]).len(), 1, "it is not offered");
        assert!(card(&Wish::default(), &dry_core::ui::LANGUAGES[0]).some("heading").is_none(), "and what is asked of it is not shown");
    }
}
