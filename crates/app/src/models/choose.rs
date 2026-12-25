//! What a tool changes of the models, checked: the pointer of a role, a parameter, a model's files
//! (`set_voice`, `change_model` in `tools.rs`). The preferences are written there, once all of it is right.

use dry_core::Preferences;
use dry_core::models::{Model, Role, Runs, SYSTEM, kept_as};
use dry_core::ui::LANGUAGES;

use super::{Current, Stand, called, kept, megabytes, said, shown, think};
use crate::{host, state};

/// Point a role to a model, when it can do that here now.
pub fn point(preferences: &mut Preferences, current: &Current, role: Role, id: &str) -> Result<(), String> {
    let yes = || format!("{id}: it is a program that runs as you, and what is given to it may go to its maker. Open the page Models and say yes to its line there");
    let model = current.model(id).map_err(|unknown| match dry_core::models::shipped_endpoint(id).filter(|_| role == Role::Think) {
        Some(preset) => match think::why_not(preset) {
            Some(why) => format!("{id}: {}", LANGUAGES[0].say(why)),
            None => yes(),
        },
        None => unknown,
    })?;
    if !model.roles.contains(&role) {
        return Err(format!("{id}: it cannot {}", role.name()));
    }
    match current.stands(model) {
        stand @ (Stand::Not(_) | Stand::ThinksNot(_)) => return Err(format!("{id}: {}", said(&stand, &LANGUAGES[0]))),
        Stand::WantsYes => return Err(yes()),
        stand @ (Stand::NotFetched { .. } | Stand::Fetching { .. }) => return Err(format!("{id}: {}. Fetch its files first: set_voice with model {id:?} and files \"fetch\"", said(&stand, &LANGUAGES[0]))),
        _ => {}
    }
    if model.runs == Runs::Plug {
        // To pick it is the person's yes to run this very line.
        preferences.parameters.insert(kept_as(id, super::AGREED), model.program.clone());
    }
    preferences.models.point(role, id);
    Ok(())
}

/// Set one parameter of a model; an empty value is its own again.
pub fn set(preferences: &mut Preferences, model: &Model, key: &str, value: &str) -> Result<(), String> {
    let keys = || model.parameters.iter().map(|one| one.key.as_str()).collect::<Vec<_>>().join(", ");
    let one = model.parameters.iter().find(|one| one.key == key).ok_or_else(|| format!("{key}: not something to set of {} ({})", model.id, keys()))?;
    let voices: Vec<String> = super::sources::voices(model).into_iter().map(|voice| voice.name).collect();
    let value = one.check(value, &voices)?;
    let is_own = value == one.default;
    if model.id != SYSTEM {
        let place = kept_as(&model.id, key);
        match is_own {
            true => preferences.parameters.remove(&place),
            false => preferences.parameters.insert(place, value),
        };
        return Ok(());
    }
    // The device's own have always been kept with how the app hears and speaks.
    let kept = Some(value).filter(|_| !is_own);
    match key {
        "voice" => preferences.voice.voice = kept,
        "speed" => preferences.voice.speed = kept,
        _ => preferences.voice.may_send_sound = kept.map(|_| "yes".to_string()),
    }
    Ok(())
}

/// Keep whether sound may go to the server that listens. A yes is kept as the address it was given for, so
/// it is none for another the file names later.
pub fn may_send(preferences: &mut Preferences, current: &Current, listens: &Model, answer: &str) -> Result<(), String> {
    let place = kept_as(&listens.id, "away");
    match answer {
        "no" | "off" => drop(preferences.parameters.remove(&place)),
        _ if !current.sends_away(listens) => return Err(format!("{}: the sound stays on this device", listens.id)),
        yes if yes == "yes" || yes == "on" || yes == listens.address => drop(preferences.parameters.insert(place, listens.address.clone())),
        _ => return Err(format!("{answer}: may_send_sound is \"yes\" or \"no\", or the address {} has now: {}", listens.id, listens.address)),
    }
    Ok(())
}

/// Take one of the person's own away, for good: who thought by it is nobody then, and no other in its place. What
/// was set of it goes too, so that a later one of its name does not begin with it.
#[allow(clippy::needless_pass_by_ref_mut)] // it reads the state again
pub fn take_away(id: &str, cx: &mut gpui::App) -> Result<(), String> {
    crate::with_store(cx, |store| {
        let runs: Vec<String> = crate::instances::all(store, &mut Vec::new()).into_iter().filter(|one| one.instance.model == id).map(|one| one.instance.id).collect();
        if !runs.is_empty() {
            return Err(format!("{id}: {} asks it; have it ask another first, on its own page", runs.join(", ")));
        }
        let mut preferences: Preferences = state::changeable(state::read_or_new(store, state::PREFERENCES))?;
        if preferences.models.think.as_deref() == Some(id) {
            preferences.models.think = None;
        }
        let parameters = super::current(cx).model(id)?.parameters.iter().map(|one| one.key.clone()).chain([super::AGREED.to_string()]).collect::<Vec<_>>();
        parameters.iter().for_each(|key| drop(preferences.parameters.remove(&kept_as(id, key))));
        state::write(store, state::PREFERENCES, None, &preferences)?;
        crate::tools::call(store, "remove", serde_json::json!({ "kind": "model", "name": id })).map(drop)
    })??;
    crate::reload(cx)
}

/// Fetch a model's files, stop that, or remove them.
pub fn files(current: &Current, id: &str, what: &str) -> Result<String, String> {
    let model = current.model(id)?;
    let folder = current.folder.as_ref().filter(|_| !model.files.is_empty()).ok_or_else(|| match current.stands(model) {
        stand @ (Stand::Not(_) | Stand::ThinksNot(_)) => format!("{id}: {}", said(&stand, &LANGUAGES[0])),
        _ => format!("{id}: it has no files of its own"),
    })?;
    match what {
        "fetch" => {
            if let stand @ Stand::Not(_) = current.stands(model) {
                return Err(format!("{id}: {}", said(&stand, &LANGUAGES[0])));
            }
            host::fetch_model(folder, model)
        }
        "stop" if kept::stop_fetching(folder, id) => Ok(format!("{id}: it stops; what came is kept")),
        "stop" => Err(format!("{id}: it is not being fetched by this program")),
        "remove" if dry_core::models::ROLES.iter().any(|role| current.picked(*role).id == id) => Err(format!("{id}: it is in use; pick another first")),
        "remove" => kept::remove(folder, model, &current.models).map(|freed| format!("{id}: {} are free again", megabytes(freed))),
        _ => Err(format!("{what}: files is \"fetch\", \"stop\" or \"remove\"")),
    }
}

/// Every model of these roles: how it stands, what can be set of it and what is.
pub fn all(current: &Current, roles: &[Role]) -> String {
    let mut lines = Vec::new();
    for role in roles {
        lines.push(format!("{}:", role.name()));
        for model in current.models.iter().filter(|model| model.roles.contains(role)) {
            let mark = if current.picked(*role).id == model.id { "*" } else { " " };
            lines.push(format!(" {mark} {}: {}. {}", model.id, called(model, &LANGUAGES[0]), said(&current.stands(model), &LANGUAGES[0])));
            let is_of_role = |one: &&dry_core::models::Parameter| one.role.is_none_or(|of| of == *role);
            lines.extend(model.parameters.iter().filter(is_of_role).map(|one| {
                let now = current.values().of(model, one);
                format!("     {} = {}: {}", one.key, if now.is_empty() { "its own" } else { &now }, shown(&one.about, &LANGUAGES[0]))
            }));
        }
    }
    lines.join("\n")
}
