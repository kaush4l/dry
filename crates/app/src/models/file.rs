//! file.rs: the file one that thinks becomes when it is added, its name, and the line its server's word on how
//! much it holds is written in.

use chat::Listed;
use dry_core::ui::outline;
use dry_core::{on_a_line, plain};
use engine::inference::length;
use engine::inference::tools;
use engine::inference::local::Api;
use gpui::App;

use super::Current;
use crate::instances::models::model_file;
use crate::store::Store;

/// A model of a server, as it was found or typed.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub base: String,
    pub api: Api,
    /// It is asked with a key the person typed.
    pub has_key: bool,
    pub model: Listed,
}

impl Offer {
    /// The person has it already: the same model at the same address.
    pub fn yours(&self, current: &Current) -> Option<String> {
        current.endpoints.values().find(|one| one.address == self.base && one.model == self.model.name).map(|one| one.name.clone())
    }

    /// Its file.
    pub fn text(&self) -> String {
        let Listed { name, makes, holds } = &self.model;
        let mut text = format!("## endpoint\n- api: {}\n- address: {}\n- model: {}\n", self.api.name(), on_a_line(&self.base), on_a_line(name));
        // (An answer of the usual length does not fit in what is shorter than it: half is the answer's.)
        if let Some(short) = holds.filter(|holds| *holds <= dry_core::engine::DEFAULT_MOST as usize) {
            text.push_str(&format!("- max_tokens: {}\n", (short / 2).max(1)));
        }
        let lines = [(self.has_key, "- key: asked\n".to_string()), (makes.sees_pictures, "- sees: pictures\n".to_string()), (makes.pictures, "- makes: pictures\n".to_string()), (holds.is_some(), format!("- says_holds: {}\n", holds.unwrap_or_default()))];
        lines.iter().filter(|(is_so, _)| *is_so).for_each(|(_, line)| text.push_str(line));
        // (What thinks on a computer is given words alone: its tools are described in them.)
        if super::paired::is_there(&self.base) {
            text.push_str("- takes_tools: no\n");
        }
        text
    }
}

/// A free name for a file made from the model's own: `large-1`, or `large-1-2` where there is one.
pub fn free_name(model: &str, current: &Current) -> String {
    let short = model.rsplit('/').next().unwrap_or(model);
    let wanted = Some(plain(short)).filter(|name| !name.is_empty()).unwrap_or_else(|| "model".into());
    let is_free = |name: &String| current.model(name).is_err() && dry_core::models::check_is_new(name).is_ok() && dry_core::models::shipped_endpoint(name).is_none();
    std::iter::once(wanted.clone()).chain((2..).map(|at| format!("{wanted}-{at}"))).find(is_free).expect("there is always a next number")
}

/// Keep what a server showed of a model of the person's, by its name: how much it holds, `says_holds`, or whether
/// it takes tools. The file changes in that line alone, and only where it is another.
pub fn keep(store: &dyn Store, name: &str, key: &str, value: &str) -> Result<bool, String> {
    let file = model_file(name);
    let Some(text) = store.read_bytes(&file)?.and_then(|bytes| String::from_utf8(bytes).ok()) else { return Ok(false) };
    let changed = outline::set(&text, "endpoint", |named| named.replace('-', "_") == key, Some(&format!("- {key}: {value}")));
    if changed == text {
        return Ok(false);
    }
    dry_core::engine::Endpoint::read(name, &changed).map_err(|problems| problems.join("\n"))?;
    store.write_bytes(&file, changed.as_bytes())?;
    Ok(true)
}

/// What servers said while they were asked, into the files of their models. Whether any changed.
pub fn keep_heard(store: &dyn Store, current: &Current) -> bool {
    let mut any = false;
    for endpoint in current.endpoints.values() {
        let holds = length::heard(&endpoint.address, &endpoint.model).filter(|heard| endpoint.says_holds.map(|says| says as usize) != Some(*heard));
        let takes = tools::heard(&endpoint.address, &endpoint.model).filter(|heard| endpoint.takes_tools != Some(*heard));
        let heard = [holds.map(|holds| ("says_holds", holds.to_string())), takes.map(|takes| ("takes_tools", if takes { "yes" } else { "no" }.to_string()))];
        for (key, value) in heard.into_iter().flatten() {
            match keep(store, &endpoint.name, key, &value) {
                Ok(changed) => any |= changed,
                Err(problem) => crate::report(&format!("{}: {key} was not kept: {problem}", endpoint.name)),
            }
        }
    }
    any
}

/// The same, once a request has ended, and shown.
pub fn have_heard_kept(cx: &mut App) {
    let current = super::current(cx);
    let kept = crate::with_store(cx, |store| keep_heard(store, &current));
    if kept == Ok(true)
        && let Err(problem) = crate::reload(cx)
    {
        crate::report(&problem);
    }
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use dry_core::Preferences;
    use engine::inference::Makes;
    use engine::inference::length::From;

    use super::*;
    use crate::store::Database;

    fn now(store: &dyn Store) -> Current {
        let preferences: Preferences = crate::state::read_or_new(store, crate::state::PREFERENCES);
        Current::read(store, &preferences, "en-US", &mut Vec::new())
    }

    fn offer(name: &str, holds: Option<usize>) -> Offer {
        Offer { base: "https://models.example/v1".into(), api: Api::Messages, has_key: true, model: Listed { name: name.into(), makes: Makes { sees_pictures: true, pictures: false }, holds } }
    }

    #[test]
    fn what_is_offered_becomes_a_file_that_reads_and_never_takes_anothers_name() {
        let store = Database::in_memory();
        for (at, holds) in [(1, None), (2, Some(200_000)), (3, Some(4_096))] {
            let offer = offer("Org/Large 1", holds);
            let name = free_name(&offer.model.name, &now(&store));
            assert_eq!(name, if at == 1 { "large-1".to_string() } else { format!("large-1-{at}") });
            crate::tools::call(&store, "save", serde_json::json!({ "kind": "model", "name": name, "text": offer.text() })).unwrap();
            let current = now(&store);
            let endpoint = current.endpoint(&name).unwrap();
            assert_eq!((endpoint.api.as_str(), endpoint.model.as_str(), endpoint.asks_key, endpoint.sees_pictures), ("messages", "Org/Large 1", true, true));
            assert_eq!(current.length(&name).unwrap().tokens, holds.unwrap_or(32_768));
            assert!(offer.yours(&current).is_some());
        }
        for taken in ["fm", "kokoro"] {
            assert_eq!(free_name(taken, &now(&store)), format!("{taken}-2"));
        }
    }

    #[test]
    fn what_a_server_said_while_it_was_asked_is_kept_in_the_models_file_and_nothing_else_of_it_changes() {
        let store = Database::in_memory();
        let text = "Mine.\n\n## endpoint\n- api: chat\n- address: http://127.0.0.1:7/heard\n<!-- a remark -->\n- model: small\n- max_tokens: 512\n- holds: 65536\n";
        crate::tools::call(&store, "save", serde_json::json!({ "kind": "model", "name": "mine", "text": text })).unwrap();
        assert_eq!(now(&store).length("mine").map(|length| (length.tokens, length.from)), Some((65_536, From::File)));
        assert!(!keep_heard(&store, &now(&store)));
        length::hear("http://127.0.0.1:7/heard", "small", 8_192);
        assert!(keep_heard(&store, &now(&store)));
        length::forget("http://127.0.0.1:7/heard", "small");
        assert_eq!(now(&store).length("mine").map(|length| (length.tokens, length.from)), Some((8_192, From::Server)));
        tools::hear("http://127.0.0.1:7/heard", "small", true);
        assert!(keep_heard(&store, &now(&store)));
        tools::forget("http://127.0.0.1:7/heard", "small");
        assert_eq!(now(&store).endpoint("mine").unwrap().takes_tools, Some(true));
        let kept = String::from_utf8(store.read_bytes(&model_file("mine")).unwrap().unwrap()).unwrap();
        assert_eq!(kept.replace("- says_holds: 8192\n", "").replace("- takes_tools: yes\n", ""), text);
    }
}
