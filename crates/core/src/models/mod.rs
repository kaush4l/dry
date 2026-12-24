//! Models: who hears, who speaks and who thinks, and what can be set of each. One pointer for each role,
//! in the preferences, names a model; a model is a file (`file.rs`) that says who does the work and
//! describes its own parameters (`parameter.rs`). So another one, or another parameter, is only a file.
//!
//! ```text
//!   role ──pointer──► models/{name}/model.md ──runs:──► this device · this app · a server
//!                          └── ## parameter ──► the page's controls, the tool's check
//! ```
//!
//! No file is read or fetched here: the app does that (`crates/app/src/models`).

pub mod file;
pub mod parameter;

use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

pub use file::{APIS, File, Model, ROLES, Role, Runs, SHAPES, Shape, host};
pub use parameter::{Kind, Only, Parameter};

use crate::engine::Endpoint;
use crate::ui::outline;
use crate::voice::{Settings, VoicePicks};

/// The models the app knows of, each by its folder's name, with its file's text.
const SHIPPED: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/models.rs"));

/// What the device itself brings: who hears and speaks until another is picked.
pub const SYSTEM: &str = "system";
/// The server connected on the chat's page: who thinks until another is picked.
pub const CHAT: &str = "chat";

/// The models the app knows of. (The build read each, so none fails here.)
pub fn shipped() -> &'static [Model] {
    static READ: OnceLock<Vec<Model>> = OnceLock::new();
    READ.get_or_init(|| SHIPPED.iter().filter_map(|(id, text)| Model::read(id, text).ok()).collect())
}

/// Whether a person's own model may be called `name`.
pub fn check_name(name: &str) -> Result<(), String> {
    match name {
        _ if !outline::is_name(name) => Err(format!("{name}: a name is lower-case letters, digits and dashes")),
        _ => check_is_new(name),
    }
}

/// The file of a model the app ships.
pub fn shipped_text(name: &str) -> Option<&'static str> {
    SHIPPED.iter().find(|(id, _)| *id == name).map(|(_, text)| *text)
}

/// Whether no model the app knows is called that: of two with one name, only one could be picked.
pub fn check_is_new(name: &str) -> Result<(), String> {
    if shipped().iter().any(|model| model.id == name) { Err(format!("{name}: a model the app knows already; another name")) } else { Ok(()) }
}

/// A person's endpoint file (`models/local.md`) is a model that thinks. Its parameters are those of
/// every server asked to think (`models/chat/model.md`).
pub fn of_endpoint(endpoint: &Endpoint) -> Model {
    let like = shipped().iter().find(|model| model.id == CHAT);
    let parameters = like.filter(|_| endpoint.command.is_none()).map(|model| model.parameters.iter().map(|one| as_the_file_says(one, endpoint)).collect());
    Model {
        id: endpoint.name.clone(),
        name: endpoint.name.clone(),
        about: endpoint.about.clone(),
        roles: vec![Role::Think],
        runs: if endpoint.command.is_some() { Runs::Command } else { Runs::Server },
        shape: String::new(),
        languages: Vec::new(),
        licence: String::new(),
        memory: 0,
        parameters: parameters.unwrap_or_default(),
        files: Vec::new(),
        api: endpoint.api.clone(),
        address: endpoint.address.clone(),
        model: endpoint.model.clone(),
        key_from: endpoint.key_from.clone().unwrap_or_default(),
        set_at: String::new(),
        not_in_a_page: String::new(),
    }
}

/// A parameter of what thinks, with what the endpoint's file says of it in place of the default: how long
/// an answer may be, and how much the model holds, which is also the most that can be picked.
fn as_the_file_says(one: &Parameter, endpoint: &Endpoint) -> Parameter {
    let mut one = one.clone();
    match (one.key.as_str(), &mut one.kind, endpoint.holds) {
        ("max-tokens", Kind::Number { least, most, .. }, holds) => {
            one.default = endpoint.limit.to_string();
            let limit = endpoint.limit as f32;
            (*least, *most) = (least.min(limit), holds.map_or(*most, |holds| most.min(holds as f32)).max(limit));
        }
        ("context", Kind::OneOf(lengths), Some(holds)) => {
            let exact = lengths.iter().find(|name| tokens(name) == Some(holds)).cloned().unwrap_or_else(|| holds.to_string());
            lengths.retain(|name| tokens(name).is_some_and(|tokens| tokens < holds));
            lengths.push(exact.clone());
            one.default = exact;
        }
        _ => {}
    }
    one
}

/// `64K` as a number of tokens.
fn tokens(name: &str) -> Option<u32> {
    let (number, times) = name.strip_suffix('K').map(|number| (number, 1_024)).or_else(|| name.strip_suffix('M').map(|number| (number, 1_024 * 1_024)))?;
    number.parse::<u32>().ok()?.checked_mul(times)
}

/// The pointer of each role, as kept: left out, the role's first.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ModelPicks {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub listen: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speak: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub think: Option<String>,
}

impl ModelPicks {
    pub fn is_empty(&self) -> bool {
        *self == ModelPicks::default()
    }

    pub fn of(&self, role: Role) -> &str {
        let (picked, first) = match role {
            Role::Listen => (&self.listen, SYSTEM),
            Role::Speak => (&self.speak, SYSTEM),
            Role::Think => (&self.think, CHAT),
        };
        picked.as_deref().unwrap_or(first)
    }

    pub fn point(&mut self, role: Role, id: &str) {
        let picked = match role {
            Role::Listen => &mut self.listen,
            Role::Speak => &mut self.speak,
            Role::Think => &mut self.think,
        };
        *picked = Some(id.to_string());
    }
}

/// The parameters as kept, with the ones a device's own voice has always had where they always were:
/// `## voice` keeps those of `system`, `## parameters` every other model's.
pub struct Values<'a> {
    pub voice: &'a VoicePicks,
    pub others: &'a BTreeMap<String, String>,
}

/// What a parameter is kept under (a model's name has no `_`): `kokoro_speed`.
pub fn kept_as(model: &str, key: &str) -> String {
    format!("{model}_{key}")
}

impl Values<'_> {
    /// What is set, or else the parameter's default. One that cannot be any more (a file changed) is as
    /// if it was never set.
    pub fn of(&self, model: &Model, parameter: &Parameter) -> String {
        let voice = self.voice;
        let kept = match (model.id.as_str(), parameter.key.as_str()) {
            (SYSTEM, "voice") => voice.voice.clone().filter(|voice| voice != crate::voice::BY_LANGUAGE),
            (SYSTEM, "speed") => voice.speed.clone(),
            (SYSTEM, "away") => voice.may_send_sound.clone(),
            (id, key) => self.others.get(&kept_as(id, key)).cloned(),
        };
        kept.and_then(|kept| parameter.check(&kept, &[]).ok()).unwrap_or_else(|| parameter.default.clone())
    }

    /// Whether the person said yes to sound going away to this model. A server has no such parameter to
    /// show: the chat asks before the first time, and the address they said yes to is kept as if it had
    /// one. So a yes ends when the file names another server.
    pub fn may_send(&self, model: &Model) -> bool {
        match model.runs {
            Runs::Server => self.others.get(&kept_as(&model.id, "away")).is_some_and(|away| *away == model.address),
            _ => self.named(model, "away").is_some_and(|away| away == "on"),
        }
    }

    /// The same by the parameter's key; none: the model has no such one.
    pub fn named(&self, model: &Model, key: &str) -> Option<String> {
        model.parameters.iter().find(|one| one.key == key).map(|one| self.of(model, one))
    }
}

/// How the app hears and speaks, with what the person set of the models picked: the voice and the speed
/// are the speaker's, and whether sound may leave this device is asked for each listener. (The wake word
/// is heard by the device's own, whose yes `settings` has already.)
pub fn in_force(settings: Settings, values: &Values, listens: &Model, speaks: &Model) -> Settings {
    let voice = values.named(speaks, "voice").filter(|voice| !voice.is_empty());
    let speed = values.named(speaks, "speed").and_then(|speed| speed.parse().ok()).unwrap_or(1.);
    let may_send_sound = values.may_send(listens);
    Settings { voice, speed, may_send_sound, ..settings }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Document as _, Preferences};

    #[test]
    fn every_role_has_a_shipped_model_to_begin_with_and_it_is_picked() {
        let picks = ModelPicks::default();
        for role in ROLES {
            let first = shipped().iter().find(|model| model.id == picks.of(role)).unwrap();
            assert!(first.roles.contains(&role) && first.files.is_empty(), "nothing is to be fetched for it");
        }
        assert_eq!(shipped().len(), SHIPPED.len());
    }

    #[test]
    fn what_a_shipped_model_would_fetch_is_known_to_the_byte() {
        let of = |id: &str| shipped().iter().find(|model| model.id == id).unwrap();
        assert_eq!((of("whisper-base").bytes(), of("whisper-base").hosts()), (77_931_196, vec!["huggingface.co"]));
        assert_eq!(of("kokoro").bytes(), 344_684_454);
        assert_eq!(of("kokoro").hosts(), ["huggingface.co", "raw.githubusercontent.com"]);
        assert!(of("whisper-base").knows("es-MX") && !of("whisper-base").knows("ja-JP"));
    }

    #[test]
    fn an_endpoint_file_of_today_is_a_model_that_thinks() {
        let endpoint = Endpoint::read("local", "On this machine.\n\n## endpoint\n- api: chat\n- address: http://127.0.0.1:1/v1\n- model: m\n").unwrap();
        let model = of_endpoint(&endpoint);
        assert_eq!((model.runs, &model.roles[..]), (Runs::Server, &[Role::Think][..]));
        assert!(model.parameters.iter().any(|one| one.key == "temperature"));
        let program = Endpoint::read("claude", "One.\n\n## endpoint\n- api: command\n- command: claude -p\n").unwrap();
        assert!(of_endpoint(&program).parameters.is_empty(), "a program takes none of them");
    }

    #[test]
    fn the_pointer_and_what_was_set_are_kept_in_a_file_and_come_back() {
        for file in ["preferences.md", "preferences.toml"] {
            let mut preferences = Preferences::default();
            preferences.models.point(Role::Speak, "kokoro");
            preferences.parameters.insert(kept_as("kokoro", "speed"), "1.25".into());
            preferences.parameters.insert(kept_as("far", "away"), "https://ears.example:8443/v1".into());
            let text = preferences.to_file(file).unwrap();
            let back = Preferences::from_file(file, &text).unwrap();
            assert_eq!(back.notes, Vec::<String>::new(), "{text}");
            assert_eq!((back.models.of(Role::Speak), back.models.of(Role::Listen)), ("kokoro", SYSTEM));
            assert_eq!((back.parameters["kokoro_speed"].as_str(), back.parameters["far_away"].as_str()), ("1.25", "https://ears.example:8443/v1"));
        }
    }

    #[test]
    fn a_devices_own_voice_keeps_its_place_and_a_value_that_cannot_be_is_the_default() {
        let voice = VoicePicks { speed: Some("1.5".into()), ..VoicePicks::default() };
        let others = [("kokoro_speed".to_string(), "9".to_string()), ("kokoro_voice".to_string(), "Dora".to_string())].into();
        let values = Values { voice: &voice, others: &others };
        let of = |id: &str| shipped().iter().find(|model| model.id == id).unwrap();
        assert_eq!(values.named(of("system"), "speed").unwrap(), "1.5");
        assert_eq!(values.named(of("kokoro"), "speed").unwrap(), "1");
        assert_eq!(values.named(of("kokoro"), "voice").unwrap(), "Dora");
        assert_eq!(values.named(of("kokoro"), "warmth"), None);
    }

    #[test]
    fn the_voice_and_the_speed_in_force_are_those_of_whoever_speaks() {
        let voice = VoicePicks { voice: Some("Samantha".into()), speed: Some("1.5".into()), may_send_sound: Some("yes".into()), ..VoicePicks::default() };
        let others = [("kokoro_voice".to_string(), "Dora".to_string())].into();
        let values = Values { voice: &voice, others: &others };
        let of = |id: &str| shipped().iter().find(|model| model.id == id).unwrap();
        let system = in_force(Settings::default(), &values, of("system"), of("system"));
        assert_eq!((system.voice.as_deref(), system.speed, system.may_send_sound), (Some("Samantha"), 1.5, true));
        let ours = in_force(Settings::default(), &values, of("whisper-base"), of("kokoro"));
        assert_eq!((ours.voice.as_deref(), ours.speed, ours.may_send_sound), (Some("Dora"), 1., false), "a yes was for the one it was given to");
    }
}
