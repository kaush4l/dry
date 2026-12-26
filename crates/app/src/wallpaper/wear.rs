//! wear.rs: a wallpaper that is picked is put on beside the window's own thread. To paint one, write it as a
//! JPEG and frost it takes from a tenth of a second to some seconds, and a window that waits for it stands still.
//!
//! ```text
//!   press ─► its ring at once ─► another thread: the tool, on a store of its own ─► its picture made ready to draw
//!                                                                                        │
//!   the state is read again, and `background::apply` takes the picture that is ready ◄──┘
//! ```
//!
//! They are put on one at a time. One that was picked over by another before its turn came is left out, so the
//! last one picked is the one that stays.

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};

use dry_core::ui::{Call, Given};
use dry_core::{Preferences, id};
use gpui::{App, AppContext as _, Global, Window};
use serde_json::Value;

use super::{TOOL, word_of};
use crate::background::{self, Background};
use crate::components::Typed;
use crate::{StateSource, state, tools};

/// The wallpaper that is being put on, by its word: it is shown as picked already.
struct Coming(String);

impl Global for Coming {}

/// The word of the wallpaper being put on, when one is.
pub(super) fn coming(cx: &App) -> Option<&str> {
    cx.try_global::<Coming>().map(|coming| coming.0.as_str())
}

/// How many were picked since the app began: the number of the last one.
static PICKED: AtomicUsize = AtomicUsize::new(0);
/// Held by the one that is put on now.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// One is picked now: its number, and its ring. A file has its turn from here, and not from when it is read.
pub(super) fn picked(word: &str, window: &mut Window, cx: &mut App) -> usize {
    cx.set_global(Coming(word.to_string()));
    window.refresh();
    PICKED.fetch_add(1, Ordering::SeqCst) + 1
}

pub(super) fn is_last(number: usize) -> bool {
    PICKED.load(Ordering::SeqCst) == number
}

/// It came to nothing, or it is on: no ring says any more that it comes.
pub(super) fn is_past(number: usize, cx: &mut App) {
    if is_last(number) && cx.has_global::<Coming>() {
        cx.remove_global::<Coming>();
    }
}

pub fn press(call: Call, kept: &Typed, back: bool, arguments: Value, window: &mut Window, cx: &mut App) {
    let Some(StateSource::Folder(folder)) = cx.try_global::<StateSource>() else { return };
    let (folder, kept, handle) = (folder.clone(), kept.clone(), window.window_handle());
    let word = call.with.iter().find_map(|(_, given)| if let Given::Words(words) = given { Some(word_of(words)) } else { None });
    let number = picked(word.unwrap_or_default(), window, cx);
    // Now, and not once it is on: by then the person may have opened another dialog.
    crate::sent(&call, &kept, window, cx);
    let working = cx.background_executor().spawn(async move { put_on(&folder, arguments, || is_last(number)) });
    cx.spawn(async move |cx| {
        let done = working.await;
        // Of the app and not of the window, which may be closed meanwhile while the app goes on.
        let problem = cx.update(|cx| {
            is_past(number, cx);
            match done {
                Ok(None) => return None,
                Ok(Some(ready)) => {
                    if let Some(ready) = ready {
                        background::have_ready(ready, cx);
                    }
                    if let Some(hosted) = cx.try_global::<crate::Hosted>() {
                        hosted.0.acted();
                    }
                }
                Err(problem) => return Some(problem),
            }
            if let Err(problem) = crate::look_and_reload(cx) {
                crate::report(&format!("state not read again: {problem}"));
            }
            None
        });
        // (It fails only when the window was closed meanwhile, and then no one waits.)
        let _ = cx.update_window(handle, |_, window, cx| match problem {
            Some(problem) => crate::refused(&problem, &call, &kept, back, window, cx),
            None => window.refresh(),
        });
    })
    .detach();
}

/// Call the tool, and make the picture the look then names. `None`: another was picked meanwhile.
/// Within it, no picture is one that is not there: for "none", or one that `apply` will say is broken.
fn put_on(folder: &Path, arguments: Value, is_wanted: impl Fn() -> bool) -> Result<Option<Option<Background>>, String> {
    // (Poisoned: one before this panicked, and what it left is whole, as the store keeps it.)
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    if !is_wanted() {
        return Ok(None);
    }
    let store = state::open(folder)?;
    tools::call(store.as_ref(), TOOL, arguments)?;
    let preferences: Preferences = state::read_or_new(store.as_ref(), state::PREFERENCES);
    let (look, _) = state::read_themes(store.as_ref()).0.with_preferences(&preferences, &[]);
    let picture = look.picture(id::PICTURE_BACKGROUND).and_then(|name| state::picture(store.as_ref(), &look.current().name, name).ok());
    Ok(Some(picture.and_then(|picture| Background::make(&picture, look.size(id::GLASS_BLUR)).ok())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::background::CurrentBackground;
    use gpui::TestAppContext;
    use serde_json::json;

    /// The window is drawn meanwhile, with the ring round the one picked last.
    #[gpui::test]
    fn a_press_comes_back_at_once_and_the_last_one_picked_stays(cx: &mut TestAppContext) {
        let folder = std::env::temp_dir().join(format!("dry-wear-press-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        cx.update(|cx| {
            gpui_component::init(cx);
            cx.set_global(StateSource::Folder(folder.clone()));
            cx.set_global(crate::view::Asked(None));
            crate::reload(cx).unwrap();
        });
        let window = cx.add_window(|window, cx| {
            let stage = cx.new(crate::view::Stage::new);
            gpui_component::Root::new(stage, window, cx)
        });
        let pick = |picture: &str, cx: &mut TestAppContext| {
            let call = Call { tool: TOOL.into(), with: [("picture".into(), Given::Words(picture.into()))].into() };
            window.update(cx, |_, window, cx| crate::press(call, &Typed::default(), window, cx)).unwrap();
        };
        let picture = |cx: &mut TestAppContext| cx.update(|cx| cx.try_global::<CurrentBackground>()?.0.as_ref().map(|shown| shown.picture.to_string()));
        let before = picture(cx);
        pick("dots", cx);
        pick("dawn", cx);
        assert_eq!((picture(cx), cx.update(|cx| coming(cx).map(str::to_string))), (before, Some("dawn".to_string())));
        cx.run_until_parked();
        assert_eq!(picture(cx).unwrap().split('-').next(), Some("dawn"));
        assert_eq!(cx.update(|cx| coming(cx).map(str::to_string)), None);
        // One that cannot be put on leaves the one there is, and no ring round it.
        pick("beach", cx);
        cx.run_until_parked();
        assert_eq!(picture(cx).unwrap().split('-').next(), Some("dawn"));
        assert_eq!(cx.update(|cx| coming(cx).map(str::to_string)), None);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn the_picture_is_ready_to_draw_and_one_picked_over_is_left_out() {
        let folder = std::env::temp_dir().join(format!("dry-wear-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        assert!(put_on(&folder, json!({ "picture": "hills" }), || false).unwrap().is_none());
        assert!(state::open(&folder).unwrap().read(state::PREFERENCES).is_none(), "it was put on all the same");

        let ready = put_on(&folder, json!({ "picture": "dots" }), || true).unwrap().flatten().unwrap();
        let loaded = state::load(state::open(&folder).unwrap().as_ref(), &[]);
        let wanted = loaded.background.unwrap();
        // What the window reads next is this one, so nothing is made on its thread.
        assert!(matches!(background::next(Some(&ready), Some((&wanted, loaded.look.size(id::GLASS_BLUR)))), background::Next::Keep));

        assert!(put_on(&folder, json!({ "picture": "none" }), || true).unwrap().unwrap().is_none());
        assert!(put_on(&folder, json!({ "picture": "beach" }), || true).is_err());
        let _ = std::fs::remove_dir_all(&folder);
    }
}
