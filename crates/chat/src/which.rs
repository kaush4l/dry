//! which.rs: which model an agent asks, and what is known of the ones there are.
//!
//! ```text
//!   the person pinned this agent to one?  ──yes──► that one
//!         │ no
//!   the super agent picked one for this item, of those the person lets it? ──yes──► that one, and why
//!         │ no
//!   the app's one model
//! ```
//!
//! The app says which models there are (`Choices`): it reads their files, and which one the person
//! pointed at. One that is gone, or was never allowed, gives way to the app's, and that is said.

use std::collections::BTreeMap;
use std::sync::Arc;

use engine::inference::session::News;
use engine::inference::{Answered, Asked, Gave, Makes, Offered, Picture};
use engine::inference::line::Stand;
use engine::{Error, Inference};
use serde::{Deserialize, Serialize};

use crate::{Settings, inference_in};

/// Why a model is asked, where nobody wrote a reason for it: a page says these in the app's language.
pub const ONE_MODEL: &str = "the app's one model";
pub const PINNED: &str = "pinned by you";
pub const PINNED_TO_IT: &str = "pinned to it";

/// What the app's own model is called where it is not one of the person's files.
pub const THE_APPS: &str = "the app's";

/// A model that is there, besides the app's own.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    /// What the person calls it: its file's name.
    pub name: String,
    pub settings: Settings,
    /// The person lets the super agent pick it. Without that, nothing is sent to it but by a pin.
    pub may_be_picked: bool,
    /// Why it cannot be asked now.
    pub why_not: Option<String>,
}

/// The models there are, as the app has them now.
#[derive(Debug, Clone, PartialEq)]
pub struct Choices {
    /// The app's one model, and its file's name.
    pub app: Settings,
    pub name: String,
    pub others: Vec<Choice>,
    /// Only these may be picked, of the ones the person lets it: what the file of who picks says. None named: all.
    pub may_use: Vec<String>,
}

/// A model picked for an item, and why.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pick {
    pub model: String,
    pub why: String,
}

/// The model that is asked.
#[derive(Debug, Clone, PartialEq)]
pub struct Chosen {
    pub name: String,
    pub settings: Settings,
    pub why: String,
    /// What was wanted and could not be had, for the page to say.
    pub instead: Option<String>,
}

impl Choices {
    /// The app's model, and no other.
    pub fn only(app: Settings) -> Choices {
        Choices { app, name: THE_APPS.to_string(), others: Vec::new(), may_use: Vec::new() }
    }

    /// The same models with another as the app's, for work that keeps the one it began with; where that one cannot
    /// be asked now, as they are.
    pub fn led_by(&self, name: &str) -> Choices {
        let Some(led) = self.other(name).filter(|choice| choice.why_not.is_none()) else { return self.clone() };
        let before = Choice { name: self.name.clone(), settings: self.app.clone(), may_be_picked: false, why_not: (!self.app.is_connected()).then(|| "it cannot be asked now".to_string()) };
        let others = self.others.iter().filter(|choice| choice.name != name).cloned().chain([before]).collect();
        Choices { app: led.settings.clone(), name: name.to_string(), others, may_use: self.may_use.clone() }
    }

    /// The same, of which only these may be picked. It takes away, and gives nothing: the person's own leave stays.
    pub fn within(self, may_use: &[String]) -> Choices {
        Choices { may_use: may_use.to_vec(), ..self }
    }

    pub(crate) fn is_let(&self, name: &str) -> bool {
        self.may_use.is_empty() || self.may_use.iter().any(|one| one == name)
    }

    /// Every key that is asked for: what is kept or shown is held against these.
    pub fn keys(&self) -> Vec<engine::inference::key::Key> {
        std::iter::once(&self.app).chain(self.others.iter().map(|choice| &choice.settings)).map(|settings| settings.key.clone()).filter(|key| key.is_set()).collect()
    }

    fn other(&self, name: &str) -> Option<&Choice> {
        self.others.iter().find(|choice| choice.name == name)
    }

    /// The first of the three that there is.
    pub fn choose(&self, pin: Option<&str>, picked: Option<&Pick>) -> Chosen {
        if let Some(pin) = pin.filter(|pin| *pin != self.name) {
            return self.pinned(pin);
        }
        if pin.is_some() {
            return self.the_apps(PINNED_TO_IT);
        }
        let Some(picked) = picked else { return self.the_apps(ONE_MODEL) };
        if picked.model == self.name && self.is_let(&self.name) {
            return self.the_apps(&picked.why);
        }
        let settings = self.other(&picked.model).filter(|choice| choice.may_be_picked && choice.why_not.is_none() && self.is_let(&choice.name)).map(|choice| choice.settings.clone());
        match settings {
            Some(settings) => Chosen { name: picked.model.clone(), settings, why: picked.why.clone(), instead: None },
            None => self.instead(&picked.model, &self.refuses(&picked.model)),
        }
    }

    /// This one in place of another that gives no answer, where it is there and can be asked. That it may is for who asks to see to.
    pub(crate) fn stands_in(&self, name: &str, of: &str) -> Option<Chosen> {
        let chosen = self.choose(Some(name), None);
        let can_be_asked = chosen.instead.is_none() && chosen.settings.is_connected();
        can_be_asked.then(|| Chosen { why: format!("in place of {of}, which gave no answer"), ..chosen })
    }

    /// Whether the model of this name is there, and on this computer.
    pub(crate) fn is_here(&self, name: &str) -> bool {
        let chosen = self.choose(Some(name), None);
        chosen.instead.is_none() && chosen.settings.stays_here()
    }

    /// A pin is the name of a model's file. One that is gone is not asked of another server: that one would not
    /// have it.
    fn pinned(&self, pin: &str) -> Chosen {
        let why = PINNED.to_string();
        match self.other(pin) {
            Some(Choice { why_not: Some(why), .. }) => self.instead(pin, why),
            Some(choice) => Chosen { name: pin.to_string(), settings: choice.settings.clone(), why, instead: None },
            None => self.instead(pin, "there is no such model"),
        }
    }

    fn the_apps(&self, why: &str) -> Chosen {
        Chosen { name: self.name.clone(), settings: self.app.clone(), why: why.to_string(), instead: None }
    }

    fn instead(&self, wanted: &str, why_not: &str) -> Chosen {
        Chosen { instead: Some(format!("{wanted} could not be asked: {why_not}")), ..self.the_apps(&format!("in place of {wanted}")) }
    }

    /// Why this one is not the super agent's to pick.
    fn refuses(&self, name: &str) -> String {
        match self.other(name) {
            _ if !self.is_let(name) => format!("its file lets it use only {}", self.may_use.join(", ")),
            None => "there is no such model".to_string(),
            Some(choice) if !choice.may_be_picked => "you have not let the super agent use it".to_string(),
            Some(choice) => choice.why_not.clone().unwrap_or_default(),
        }
    }

    /// Those the super agent may pick now, the app's own first.
    pub fn to_pick(&self) -> Vec<&str> {
        let others = self.others.iter().filter(|choice| choice.may_be_picked && choice.why_not.is_none());
        std::iter::once(self.name.as_str()).chain(others.map(|choice| choice.name.as_str())).filter(|name| self.is_let(name)).collect()
    }

    /// What the super agent is told of each it may pick: facts, and none of its fame.
    pub fn told(&self, tallies: &BTreeMap<String, Tally>) -> String {
        let line = |name: &str| {
            let settings = self.other(name).map_or(&self.app, |choice| &choice.settings);
            let reads = Some(format!("reads {} tokens", settings.told().length().tokens));
            let sees = settings.sees_pictures.then(|| "sees pictures".to_string());
            let place = if settings.stays_here() { "on this computer" } else { "elsewhere" };
            let known = tallies.get(name).map(Tally::told).unwrap_or_else(|| "not used here yet".to_string());
            let facts: Vec<String> = reads.into_iter().chain(sees).chain([place.to_string(), known]).collect();
            format!("- {name}: {}", facts.join("; "))
        };
        self.to_pick().into_iter().map(line).collect::<Vec<_>>().join("\n")
    }
}

/// How a model has done here, counted from the quests' records.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Tally {
    pub calls: u32,
    pub seconds: u32,
    /// By role: how many items it handed in, and how many of them were right at the first try.
    pub by_role: BTreeMap<String, (u32, u32)>,
}

impl Tally {
    fn told(&self) -> String {
        let speed = self.seconds.checked_div(self.calls).map(|each| format!("about {each} s an answer here"));
        let roles = self.by_role.iter().map(|(role, (tried, right))| format!("as {role}, {right} of {tried} right at the first try"));
        speed.into_iter().chain(roles).collect::<Vec<_>>().join("; ")
    }
}

/// The model of one agent. A member of its team that is pinned to another is asked by the same order.
pub(crate) struct Among {
    choices: Choices,
    own: Arc<dyn Inference>,
    instead: Option<String>,
    /// How whoever asks stands in the line of its server, and who is told of the answer as it comes.
    stand: Stand,
}

impl Among {
    pub fn of(choices: &Choices, pin: Option<&str>, reasoning: Option<&str>, stand: Stand) -> Arc<dyn Inference> {
        let Chosen { settings, instead, .. } = choices.choose(pin, None);
        let settings = Settings { reasoning: reasoning.map_or(settings.reasoning.clone(), str::to_string), ..settings };
        Arc::new(Among { choices: choices.clone(), own: inference_in(&settings, stand.clone()), instead, stand })
    }
}

impl Inference for Among {
    fn ask<'a>(&'a self, prompt: &'a str, picture: Option<&'a Picture>) -> Asked<'a, Result<String, Error>> {
        self.own.ask(prompt, picture)
    }

    fn ask_within<'a>(&'a self, prompt: &'a str, picture: Option<&'a Picture>, most: Option<usize>) -> Asked<'a, Result<Answered, Error>> {
        self.own.ask_within(prompt, picture, most)
    }

    fn ask_with<'a>(&'a self, prompt: &'a str, picture: Option<&'a Picture>, most: Option<usize>, tools: &'a [Offered]) -> Asked<'a, Result<Gave, Error>> {
        self.own.ask_with(prompt, picture, most, tools)
    }

    fn keeps(&self) -> bool {
        self.own.keeps()
    }

    fn goes_on<'a>(&'a self, news: &'a News) -> Asked<'a, Result<Gave, Error>> {
        self.own.goes_on(news)
    }

    fn ends(&self, key: &str) {
        self.own.ends(key);
    }

    fn takes_tools(&self) -> Option<bool> {
        self.own.takes_tools()
    }

    fn learns_tools(&self) -> Asked<'_, bool> {
        self.own.learns_tools()
    }

    fn count<'a>(&'a self, text: &'a str) -> Asked<'a, Option<usize>> {
        self.own.count(text)
    }

    fn window(&self) -> Option<usize> {
        self.own.window()
    }

    fn longest_answer(&self) -> Option<usize> {
        self.own.longest_answer()
    }

    fn makes(&self) -> Makes {
        self.own.makes()
    }

    fn asked_as(&self, model: &str, reasoning: Option<&str>) -> Option<Arc<dyn Inference>> {
        Some(Among::of(&self.choices, Some(model), reasoning, self.stand.clone()))
    }

    fn about(&self) -> Vec<(String, String)> {
        let instead = self.instead.iter().map(|instead| ("in place of its own".to_string(), instead.clone()));
        self.own.about().into_iter().chain(instead).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(address: &str, model: &str) -> Settings {
        Settings { base: address.into(), model: model.into(), ..Settings::default() }
    }

    pub fn choices() -> Choices {
        let choice = |name: &str, may_be_picked, why_not: Option<&str>| Choice { name: name.into(), settings: at(&format!("https://{name}.example/v1"), name), may_be_picked, why_not: why_not.map(str::to_string) };
        let others = vec![choice("far", true, None), choice("closed", false, None), choice("keyless", true, Some("its key is not here"))];
        Choices { app: at("http://127.0.0.1:1/v1", "glimmer"), name: "local".into(), others, may_use: Vec::new() }
    }

    fn pick(model: &str) -> Pick {
        Pick { model: model.into(), why: "it reads more".into() }
    }

    #[test]
    fn a_pin_goes_before_a_pick_and_a_pick_before_the_apps() {
        let choices = choices();
        let of = |pin: Option<&str>, picked: Option<&str>| {
            let chosen = choices.choose(pin, picked.map(pick).as_ref());
            assert_eq!(chosen.instead, None);
            (chosen.name, chosen.settings.base, chosen.settings.model, chosen.why)
        };
        let is = |name: &str, base: &str, model: &str, why: &str| (name.to_string(), base.to_string(), model.to_string(), why.to_string());
        assert_eq!(of(None, None), is("local", "http://127.0.0.1:1/v1", "glimmer", "the app's one model"));
        assert_eq!(of(None, Some("far")), is("far", "https://far.example/v1", "far", "it reads more"));
        // The person's pin needs no leave of the super agent's.
        assert_eq!(of(Some("closed"), Some("far")), is("closed", "https://closed.example/v1", "closed", "pinned by you"));
        assert_eq!(of(Some("local"), Some("far")).0, "local");
    }

    #[test]
    fn one_that_was_not_allowed_or_is_gone_is_never_asked_and_that_is_said() {
        let choices = choices();
        for (wanted, why) in [("closed", "you have not let the super agent use it"), ("keyless", "its key is not here"), ("gone", "there is no such model")] {
            let chosen = choices.choose(None, Some(&pick(wanted)));
            assert_eq!((chosen.name.as_str(), chosen.settings.base.as_str()), ("local", "http://127.0.0.1:1/v1"), "{wanted}");
            assert!(chosen.instead.unwrap().contains(why), "{wanted}");
        }
        assert!(choices.choose(Some("keyless"), None).instead.unwrap().contains("its key is not here"));
        // The app's server is not asked for a model it may not have.
        let gone = choices.choose(Some("small-4bit"), None);
        assert_eq!((gone.settings.model.as_str(), gone.instead.as_deref()), ("glimmer", Some("small-4bit could not be asked: there is no such model")));
        assert_eq!(choices.to_pick(), ["local", "far"]);
    }

    #[test]
    fn what_its_file_does_not_name_is_refused_and_what_it_names_gives_nothing_more() {
        let within = |names: &[&str]| choices().within(&names.iter().map(|name| name.to_string()).collect::<Vec<_>>());
        assert_eq!((within(&["far"]).to_pick(), within(&["local", "closed"]).to_pick()), (vec!["far"], vec!["local"]));
        assert_eq!(within(&["far"]).choose(None, Some(&pick("far"))).name, "far");
        let refused = within(&["local"]).choose(None, Some(&pick("far")));
        assert_eq!((refused.name.as_str(), refused.instead.as_deref()), ("local", Some("far could not be asked: its file lets it use only local")));
        assert!(within(&["closed"]).choose(None, Some(&pick("closed"))).instead.unwrap().contains("you have not let the super agent use it"));
        // The person's own pin is not a pick.
        assert_eq!(within(&["local"]).choose(Some("far"), None).name, "far");
    }

    #[test]
    fn work_that_keeps_its_model_asks_that_one_and_the_apps_is_one_of_the_others() {
        let led = choices().led_by("far");
        assert_eq!((led.choose(None, None).name.as_str(), led.to_pick()), ("far", vec!["far"]));
        assert_eq!(led.choose(Some("local"), None).name, "local");
        assert_eq!(choices().led_by("keyless").name, "local", "one that cannot be asked is not");
    }

    #[test]
    fn the_super_agent_is_told_facts_and_only_of_those_it_may_pick() {
        let by_role = [("builder".to_string(), (4, 3))].into();
        let told = choices().told(&[("local".to_string(), Tally { calls: 10, seconds: 85, by_role })].into());
        assert_eq!(told, "- local: reads 32768 tokens; on this computer; about 8 s an answer here; as builder, 3 of 4 right at the first try\n- far: reads 32768 tokens; elsewhere; not used here yet");
    }

    #[test]
    fn a_member_of_a_team_that_is_pinned_is_asked_by_the_same_order() {
        let lead = Among::of(&choices(), None, None, Stand::default());
        let value = |inference: &Arc<dyn Inference>| inference.about().into_iter().map(|(_, value)| value).collect::<Vec<_>>().join(" ");
        assert!(value(&lead).contains("glimmer"));
        assert!(value(&lead.asked_as("far", Some("high")).unwrap()).contains("https://far.example/v1"));
        assert!(value(&lead.asked_as("keyless", None).unwrap()).contains("keyless could not be asked: its key is not here"));
        assert!(value(&lead.asked_as("small-4bit", None).unwrap()).contains("there is no such model"));
    }
}
