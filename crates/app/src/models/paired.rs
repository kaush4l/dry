//! paired.rs: what thinks on the computer that a browser's page is paired with: its programs, and the models of the
//! servers beside it. The page runs none itself; it asks that computer, which runs them (`src/serve/thinks.rs`).
//!
//! ```text
//!   GET  /v1/thinks          ──► its programs: there or not, version, signed in or not ─┐
//!   GET  /v1/thinks/servers  ──► the models of servers beside it ───────────────────────┼─► Use ─► models/{name}.md here,
//!   POST /v1/thinks/allow    ◄── the yes to a program's very line, kept there ──────────┘        its address: that computer
//! ```
//!
//! A page where nobody thinks yet takes the model that the person picked on that computer (`take_the_picked`), and
//! goes with it when they pick another there, until they pick one on the page itself (`THE_COMPUTERS`).
//!
//! The key of that address is what this page is paired by, so nobody types it, and it is in no file of a model.
//! A window has programs of its own, so all of this is empty there.

use chat::Listed;
use dry_core::remote::{THINKS, Thinker};
use dry_core::ui::{Language, Word, word};
use engine::inference::Makes;
use engine::inference::key::Key;
use engine::inference::local::Api;
use gpui::App;

use super::file::Offer;
use crate::store::Store;

/// The name of the model that thinks here only because it does on the computer: not there once the person picked one here.
const THE_COMPUTERS: &str = "models/the-computers.txt";

/// The person picked who thinks here: the computer's pick changes it no more.
pub fn is_picked_here(store: &dyn Store) -> Result<(), String> {
    match store.read_bytes(THE_COMPUTERS)? {
        Some(_) => store.remove_bytes(THE_COMPUTERS),
        None => Ok(()),
    }
}

#[cfg_attr(not(any(test, target_family = "wasm")), allow(dead_code))]
fn is_the_computers(store: &dyn Store, name: &str) -> Result<(), String> {
    store.write_bytes(THE_COMPUTERS, name.as_bytes())
}

/// Whether the computer's pick thinks here: nobody was picked on this page.
#[cfg_attr(not(any(test, target_family = "wasm")), allow(dead_code))]
fn goes_with_the_computer(store: &dyn Store, thinks: Option<&str>) -> bool {
    let its = || store.read_bytes(THE_COMPUTERS).ok().flatten();
    thinks.is_none_or(|name| its().is_some_and(|its| its == name.as_bytes()))
}

/// Whether an address is that of a computer's thinkers.
pub fn is_there(address: &str) -> bool {
    address.ends_with(THINKS)
}

/// One of them as the model it becomes here.
pub fn offer(thinker: &Thinker) -> Offer {
    let makes = Makes { sees_pictures: thinker.sees_pictures, ..Makes::default() };
    Offer { base: address(), api: Api::Chat, has_key: true, model: Listed { name: thinker.name.clone(), makes, holds: thinker.holds.map(|holds| holds as usize) } }
}

/// What a row says of one.
pub fn about(thinker: &Thinker, computer: &str, say: &Language) -> String {
    if !thinker.there {
        return say.fill(word::MODELS_NOT_THERE, &[("computer", computer)]);
    }
    let signed_in = thinker.signed_in.map(|is| say.say(if is { word::MODELS_SIGNED_IN } else { word::MODELS_NOT_SIGNED_IN }).to_string());
    [Some(thinker.version.clone()).filter(|version| !version.is_empty()), signed_in].into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

/// Use the computer's: its file is kept first, unless it is the person's already.
#[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
fn use_the_computers(offer: &Offer, cx: &mut App) -> Result<(), String> {
    let now = super::current(cx);
    let thinks = now.picks.think.as_deref();
    if offer.yours(&now).as_deref().is_some_and(|name| Some(name) == thinks) || !crate::with_store(cx, |store| goes_with_the_computer(store, thinks))? {
        return Ok(());
    }
    let name = match offer.yours(&now) {
        Some(name) => name,
        None => {
            let name = super::file::free_name(&offer.model.name, &now);
            crate::chat::ink::try_keep("save", serde_json::json!({ "kind": "model", "name": name, "text": offer.text() }), cx)?;
            name
        }
    };
    super::swap::to(&name, cx);
    if super::current(cx).picks.think.as_ref() != Some(&name) {
        return Ok(());
    }
    crate::with_store(cx, |store| is_the_computers(store, &name))??;
    crate::have_kept(cx);
    Ok(())
}

#[cfg(target_family = "wasm")]
mod here {
    use dry_core::remote::{AllowThinker, Done, Thinkers, problem_in};

    use super::*;
    use crate::models::CurrentModels;
    use crate::web::connect;

    /// The computer's name, and what this page is known by there.
    pub fn computer(cx: &App) -> Option<(String, String)> {
        connect::computer(cx)
    }

    /// Why this page has none.
    pub fn why_none(cx: &App) -> Option<Word> {
        connect::computer(cx).is_none().then(|| connect::card(cx).cannot).flatten()
    }

    pub fn address() -> String {
        format!("{}{THINKS}", engine::inference::page::origin())
    }

    pub fn key(at: &str, cx: &App) -> Option<Key> {
        let (_, token) = connect::computer(cx).filter(|_| at == address())?;
        Key::of(&token).ok()
    }

    /// Where the person picked nobody on this page, the model picked on the computer thinks.
    pub fn take_the_picked(cx: &mut App) {
        let Some((_, token)) = connect::computer(cx) else { return };
        let app = cx.to_async();
        wasm_bindgen_futures::spawn_local(async move {
            let mut picked = None;
            for are_servers in [true, false] {
                let Ok(found) = thinkers(token.clone(), are_servers).await else { return };
                picked = picked.or(found.thinkers.into_iter().find(|one| found.may_use && one.picked && one.agreed));
            }
            let Some(picked) = picked else { return };
            app.update(|cx| {
                // (Asked now: the person may have picked one meanwhile.)
                if cx.has_global::<CurrentModels>()
                    && let Err(problem) = use_the_computers(&offer(&picked), cx)
                {
                    crate::report(&problem);
                }
            });
        });
    }

    pub async fn thinkers(token: String, are_servers: bool) -> Result<Thinkers, String> {
        let path = if are_servers { format!("{THINKS}/servers") } else { THINKS.to_string() };
        let reply = connect::asked("GET", &path, Some(&token), None).await?;
        if reply.status != 200 {
            return Err(problem_in(&reply).error);
        }
        serde_json::from_str(&reply.body).map_err(|problem| problem.to_string())
    }

    pub async fn allow(token: String, one: Thinker) -> Result<(), String> {
        let asked = serde_json::to_value(AllowThinker { name: one.name, line: one.line }).map_err(|problem| problem.to_string())?;
        let reply = connect::asked("POST", &format!("{THINKS}/allow"), Some(&token), Some(&asked)).await?;
        if reply.status != 200 {
            return Err(problem_in(&reply).error);
        }
        serde_json::from_str::<Done>(&reply.body).map(|_| ()).map_err(|problem| problem.to_string())
    }
}

#[cfg(not(target_family = "wasm"))]
mod here {
    use dry_core::remote::Thinkers;

    use super::*;

    pub fn computer(_: &App) -> Option<(String, String)> {
        None
    }

    pub fn why_none(_: &App) -> Option<Word> {
        None
    }

    pub fn address() -> String {
        THINKS.to_string()
    }

    pub fn key(_: &str, _: &App) -> Option<Key> {
        None
    }

    pub async fn thinkers(_: String, _: bool) -> Result<Thinkers, String> {
        Ok(Thinkers::default())
    }

    pub async fn allow(_: String, _: Thinker) -> Result<(), String> {
        Ok(())
    }
}

#[cfg(target_family = "wasm")]
pub use here::take_the_picked;
pub use here::{address, allow, computer, key, thinkers, why_none};

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;

    #[test]
    fn one_becomes_a_model_whose_file_names_the_computer_and_no_secret() {
        let thinker = Thinker { name: "1234/large-1".into(), there: true, sees_pictures: true, holds: Some(65_536), ..Thinker::default() };
        let text = offer(&thinker).text();
        assert_eq!(text, "## endpoint\n- api: chat\n- address: /v1/thinks\n- model: 1234/large-1\n- key: asked\n- sees: pictures\n- says_holds: 65536\n- takes_tools: no\n");
    }

    #[test]
    fn a_row_says_whether_it_is_there_and_who_it_says_is_signed_in() {
        let say = Language::named("English").unwrap();
        let one = Thinker { there: true, version: "2.1".into(), signed_in: Some(false), ..Thinker::default() };
        assert_eq!(about(&one, "Studio", say), format!("2.1 · {}", say.say(word::MODELS_NOT_SIGNED_IN)));
        assert!(about(&Thinker::default(), "Studio", say).contains("Studio"));
        assert_eq!(about(&Thinker { there: true, ..Thinker::default() }, "Studio", say), "", "what it does not say is not made up");
    }

    #[test]
    fn the_computers_pick_is_gone_with_until_the_person_picks_one_here() {
        let store = crate::store::Database::in_memory();
        assert!(goes_with_the_computer(&store, None));
        assert!(!goes_with_the_computer(&store, Some("first")), "picked here");
        is_the_computers(&store, "first").unwrap();
        assert!(goes_with_the_computer(&store, Some("first")) && !goes_with_the_computer(&store, Some("another")));
        store.write_bytes("models/first.md", b"## endpoint\n- api: chat\n- address: http://127.0.0.1:1/v1\n- model: first\n").unwrap();
        crate::tools::call(&store, "change_model", serde_json::json!({ "model": "first" })).unwrap();
        assert!(!goes_with_the_computer(&store, Some("first")), "the same one, and now it is the person's own pick");
    }
}
