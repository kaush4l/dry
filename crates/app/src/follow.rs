//! Follow: the window keeps up with the open instance between two reloads,
//! without reading the state again: the answer its model is writing,
//! several times a second, and its artifacts, once a second.
//!
//! ```text
//!   reload ──► keep_up ──► every 100 ms, while the open instance's model is asked:
//!                            has its answer grown? ── no ──► nothing is done
//!                                   │ yes
//!                            put it in the run's last line ──► fill the page ──► draw
//!                      ──► every second, while the open instance's run goes on:
//!                            are its artifacts as the page shows them? ── yes ──► nothing is done
//!                                   │ no (a minute passed on its clock, a command wrote a file it shows)
//!                            put them in the artifact cards ──► fill the page ──► draw
//!                            did it draw anything? ── a picture that is whole ──► the newest large, the others in a line
//!                      ──► every second, while any run is at work:
//!                            how long it was, in the dashboard's numbers of it ──► fill the page ──► draw
//!   the answer is whole ──► came_back ──► reload (all of it, once)
//! ```
//!
//! Why not `reload`: it opens the store and reads every document, theme,
//! font and instance. Here the store is not opened: the records of the last
//! reload are kept, and only the open run's lines are put in again, the
//! growing one last (`shown::with_growing`), and its artifact cards
//! (`seeing::Looking`: the instance's own few files, and the clock).
//!
//! A step that ends is a reload, so a plan the instance ticked shows at
//! once. What is looked for here is what changes with no step ending: the
//! time, and a file a live artifact shows.
//!
//! A far server's instance is followed the same way: its mirror holds the
//! growing answer, which the server's stream brings. Its artifacts are not
//! this machine's to look at.

use std::rc::Rc;
use std::time::Duration;

use dry_core::engine::wire::Growing;
use dry_core::instances::{Doing, Summary};
use dry_core::ui::Data;
#[cfg(not(target_family = "wasm"))]
use gpui::AppContext as _;
use gpui::{App, Global};

use crate::instances::seeing::{self, Looking};
use crate::instances::pictures::{self, Place};
use crate::instances::{growing, shown};
use crate::quests;
use crate::tools::{milliseconds_now, own::far};
use crate::view::{CurrentSkeleton, CurrentSource};

/// How often the window looks whether the answer grew: ten times a second
/// reads as steady writing, and is the most the page is drawn for it.
const LOOK_EVERY: Duration = Duration::from_millis(100);

/// The object in `ui/objects/` whose records are the open run's lines.
const TURNS: &str = "turns";

/// The object whose records are the open instance's artifacts.
const ARTIFACTS: &str = "artifacts";

/// The objects whose records are the pictures it made: the newest, and those before it.
const PICTURES: [&str; 2] = ["newest-picture", "earlier-pictures"];

/// The object whose records are what the person's own tools say.
const OWN_TOOLS: &str = "own-tools";

/// The object whose records are the last runs, each in numbers.
const BUILDS: &str = "builds";

/// Every how many looks the artifacts and the time at work are looked at: once a second. They
/// are files on disk, and none of them changes faster than a person reads.
const ARTIFACTS_EVERY: u32 = 10;
/// The same for another computer's missions while another page is shown: every ten seconds.
const ELSEWHERE_EVERY: u32 = 100;

/// What the window needs to show the answer grow: set again by each reload.
// (`Global`: GPUI keeps one value of this type for the whole app; code
// holding the app (`cx`) reads it with `cx.try_global`, changes it with
// `cx.global_mut`.)
struct Following {
    /// The open instance, while its model is asked; else there is none to follow.
    id: Option<String>,
    /// The records the pages show, as the last reload read them, with the
    /// growing answer put in since.
    data: Data,
    /// The answer as it was last shown.
    seen: Option<Growing>,
    /// The open instance's files, while its run goes on: its artifacts are
    /// looked at again. `None`: there are none to look at, or nothing is
    /// going on that would change them before the next reload.
    artifacts: Option<Looking>,
    /// Where the pictures are, of the open instance and of those in the panes, and whether they are being looked at now.
    pictures: Vec<Place>,
    at_pictures: bool,
    /// How the computer is asked whose missions the page shows, while it is another, and whether it is asked now.
    missions_at: Option<pictures::Way>,
    at_missions: bool,
    /// The runs at work, each with how long it was when the last reload read it.
    at_work: Vec<(String, u64)>,
    /// When that was, in milliseconds since 1970.
    read: u64,
    /// How many looks there were since the last reload.
    looks: u32,
    /// Whether the timer runs already, so there is never a second.
    looking: bool,
}

impl Global for Following {}

/// After a reload: follow the open instance, if its model is asked now,
/// and its artifacts, while its run goes on. `data` and `cards` are what
/// the reload read; `files` is what to look at its artifacts with.
pub fn keep_up(cx: &mut App, data: Data, cards: &[Summary], files: Option<Looking>, pictures: Vec<Place>, missions_at: Option<pictures::Way>) {
    let id = asked_now(&data, cards);
    let seen = id.as_deref().and_then(|id| written(cx, id));
    let at_pictures = cx.try_global::<Following>().is_some_and(|following| following.at_pictures);
    let (at_missions, was_far) = cx.try_global::<Following>().map_or((false, false), |following| (following.at_missions, following.missions_at.is_some()));
    if was_far && missions_at.is_none() {
        quests::far::forget();
        far::forget();
    }
    let is_far = missions_at.is_some();
    let artifacts = files.filter(|files| goes_on(cards, &files.id));
    let looking = cx.try_global::<Following>().is_some_and(|following| following.looking);
    let at_work: Vec<_> = cards.iter().filter(|card| goes_on(cards, &card.id)).map(|card| (card.id.clone(), card.took)).collect();
    let start = (id.is_some() || artifacts.is_some() || !at_work.is_empty() || is_far) && !looking;
    cx.set_global(Following { id, data, seen, artifacts, pictures, at_pictures, missions_at, at_missions, at_work, read: milliseconds_now(), looks: 0, looking: looking || start });
    // (Once after each reload, whatever the run does: it may have made one in its last step.)
    look_for_pictures(cx);
    if is_far && !was_far {
        look_for_missions(cx);
        look_for_own_tools(cx);
    }
    if start {
        look_again_and_again(cx);
    }
}

/// Whether this instance's run goes on by itself now: its model is asked,
/// or a tool of its runs. Then a file may change, and time passes, with no
/// reload; a run that waits for the person changes nothing until they act.
fn goes_on(cards: &[Summary], id: &str) -> bool {
    cards.iter().any(|card| card.id == id && matches!(card.doing, Doing::Thinking | Doing::Working { .. }))
}

/// The id of the open instance, when its model is asked now. (The object
/// `instance` has one record, the open one's.)
fn asked_now(data: &Data, cards: &[Summary]) -> Option<String> {
    let open = data.records("instance").first()?;
    let card = cards.iter().find(|card| card.id == open.id)?;
    (card.doing == Doing::Thinking).then(|| card.id.clone())
}

/// Look every `LOOK_EVERY`, until there is no instance to follow.
fn look_again_and_again(cx: &mut App) {
    // (`cx.spawn`: a task on the window's own thread; the wait between two
    // looks holds nothing up. `detach`: it runs on by itself.)
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(LOOK_EVERY).await;
            if !cx.update(look) {
                return;
            }
        }
    })
    .detach();
}

/// Look once: show the answer if it grew, and the artifacts if they are
/// not as shown. Gives whether to look again.
fn look(cx: &mut App) -> bool {
    let following = cx.global_mut::<Following>();
    if following.id.is_none() && following.artifacts.is_none() && following.at_work.is_empty() && following.missions_at.is_none() {
        following.looking = false;
        return false;
    }
    following.looks += 1;
    let at_artifacts = following.looks.is_multiple_of(ARTIFACTS_EVERY);
    if let Some(id) = following.id.clone() {
        let now = written(cx, &id);
        if now != cx.global::<Following>().seen {
            show(cx, now);
        }
    }
    // (On another page only its sign in the list of pages may change.)
    let is_there = &*cx.global::<CurrentSource>().0.name == quests::ask::PAGE;
    if cx.global::<Following>().looks.is_multiple_of(if is_there { ARTIFACTS_EVERY } else { ELSEWHERE_EVERY }) {
        look_for_missions(cx);
    }
    if cx.global::<Following>().looks.is_multiple_of(ELSEWHERE_EVERY) {
        look_for_own_tools(cx);
    }
    if at_artifacts {
        show_artifacts(cx);
        show_time(cx);
        look_for_pictures(cx);
    }
    true
}

/// Put the answer so far in the page, and draw the window again if the page
/// shows it (the home page, say, does not).
fn show(cx: &mut App, now: Option<Growing>) {
    let language = crate::chat::ink::language(cx);
    let following = cx.global_mut::<Following>();
    let lines = shown::with_growing(following.data.records(TURNS).to_vec(), now.as_ref(), language);
    following.data.replace(TURNS, lines.clone());
    following.seen = now;
    let id = following.id.clone();
    draw_if_changed(cx);
    // A pane of the workspace that shows this instance grows with it.
    if let Some(id) = id {
        crate::workspace::drawn::grew(cx, &id, TURNS, &lines);
    }
}

/// Look at the open instance's artifacts as they are now, and put them in
/// the page when they are not as it shows them.
fn show_artifacts(cx: &mut App) {
    let language = crate::chat::ink::language(cx);
    let following = cx.global_mut::<Following>();
    let Some(files) = &following.artifacts else { return };
    let cards = artifact_cards(files, seeing::now(), language);
    if cards == following.data.records(ARTIFACTS) {
        return;
    }
    following.data.replace(ARTIFACTS, cards);
    draw_if_changed(cx);
}

/// Look for what the open instance drew since, and those in the panes, where it holds nothing up, and put it in the page
/// once it is there.
fn look_for_pictures(cx: &mut App) {
    let following = cx.global_mut::<Following>();
    if following.at_pictures || following.pictures.is_empty() {
        return;
    }
    following.at_pictures = true;
    let places = following.pictures.clone();
    let looks = async move {
        let mut new = Vec::new();
        for place in places {
            if place.look().await {
                new.push(place.id);
            }
        }
        new
    };
    // (A browser has one thread, and waits there only for its computer's answer.)
    #[cfg(not(target_family = "wasm"))]
    let looks = cx.background_spawn(looks);
    cx.spawn(async move |cx| {
        let new = looks.await;
        cx.update(|cx| {
            cx.global_mut::<Following>().at_pictures = false;
            for id in new {
                drew(cx, &id);
            }
        });
    })
    .detach();
}

/// This one drew something, or one on another computer keeps something else in front of itself: where it is shown, on the
/// page of the open one (another may be open by now) or in a pane, that is there now.
fn drew(cx: &mut App, id: &str) {
    let language = crate::chat::ink::language(cx);
    let (newest, earlier) = pictures::records(id, language);
    let seen = pictures::seen_there(id).map(|seen| shown::artifacts(shown::On::ThisMachine, Some(&Ok(seen)), language));
    crate::workspace::drawn::grew(cx, id, PICTURES[0], &newest);
    if let Some(seen) = &seen {
        crate::workspace::drawn::grew(cx, id, ARTIFACTS, seen);
    }
    let following = cx.global_mut::<Following>();
    if following.data.records("instance").first().is_none_or(|open| open.id != id) {
        return;
    }
    for (place, records) in PICTURES.into_iter().zip([newest, earlier]) {
        following.data.replace(place, records);
    }
    if let Some(seen) = seen {
        following.data.replace(ARTIFACTS, seen);
    }
    draw_if_changed(cx);
}

/// What the person's own tools say on the other computer, now and then: they stand on the dashboard here too.
fn look_for_own_tools(cx: &mut App) {
    let Some(way) = cx.global::<Following>().missions_at.clone() else { return };
    let language = crate::chat::ink::language(cx);
    let looks = async move { far::look(&way, language).await };
    #[cfg(not(target_family = "wasm"))]
    let looks = cx.background_spawn(looks);
    cx.spawn(async move |cx| {
        if looks.await {
            cx.update(|cx| {
                cx.global_mut::<Following>().data.replace(OWN_TOOLS, far::records());
                draw_if_changed(cx);
            });
        }
    })
    .detach();
}

/// The other computer's missions as it has them now, with what is open here, and what a press has it do before.
fn far_missions(posts: Vec<(String, serde_json::Value)>, cx: &mut App) {
    let following = cx.global_mut::<Following>();
    let Some(way) = following.missions_at.clone() else { return };
    // (What was pressed goes at once; to look alone, one at a time is enough.)
    if posts.is_empty() && following.at_missions {
        return;
    }
    following.at_missions = true;
    let is_pressed = !posts.is_empty();
    let language = crate::chat::ink::language(cx);
    let path = crate::with_store(cx, |store| quests::far::path(&crate::tasks::Opened::read(store), language)).unwrap_or_default();
    let looks = async move {
        if is_pressed {
            quests::far::send(&way, posts).await;
        }
        quests::far::look(&way, &path).await
    };
    #[cfg(not(target_family = "wasm"))]
    let looks = cx.background_spawn(looks);
    cx.spawn(async move |cx| {
        let is_new = looks.await;
        cx.update(|cx| {
            cx.global_mut::<Following>().at_missions = false;
            if is_new || is_pressed {
                quests::show(cx);
            }
        });
    })
    .detach();
}

fn look_for_missions(cx: &mut App) {
    far_missions(Vec::new(), cx);
}

/// A press that is another computer's to do, while its missions are shown: done there, or why not. None: it is done here.
pub fn pressed_there(tool: &str, with: &serde_json::Value, cx: &mut App) -> Option<Result<(), String>> {
    cx.try_global::<Following>()?.missions_at.as_ref()?;
    let tool = tool.replace('-', "_");
    if tool == "open_quest" {
        let word = |name: &str| with[name].as_str().map(str::trim).filter(|word| !word.is_empty()).map(str::to_string);
        let kept = crate::with_store(cx, |store| {
            let all = crate::tasks::Opened::read(store).all;
            crate::tasks::Opened { quest: word("quest"), item: word("item"), page: word("page"), step: word("step").and_then(|step| step.parse().ok()), file: word("file"), all }.keep(store)
        });
        cx.global_mut::<Following>().at_missions = false;
        look_for_missions(cx);
        return Some(kept.and_then(|kept| kept));
    }
    if tool == "begin_mission" || tool == "forget_mission" || tool == "run_made" || tool == "stop_run" {
        return Some(Err(crate::chat::ink::language(cx).say(dry_core::ui::word::QUESTS_FAR_BEGINS).to_string()));
    }
    let posts = quests::far::posts(&tool, with)?;
    far_missions(posts, cx);
    Some(Ok(()))
}

/// Whether the missions shown are another computer's.
pub fn is_far(cx: &App) -> bool {
    cx.try_global::<Following>().is_some_and(|following| following.missions_at.is_some())
}

/// Whether the page of the missions waits for the first word of another computer.
#[cfg(not(target_family = "wasm"))]
pub fn waits_for_another(cx: &mut App) -> bool {
    let is_there = &*cx.global::<CurrentSource>().0.name == quests::ask::PAGE;
    is_there && is_far(cx) && !quests::far::is_known()
}

/// Put how long the runs at work were by now in the dashboard's numbers of them.
fn show_time(cx: &mut App) {
    let language = crate::chat::ink::language(cx);
    let following = cx.global_mut::<Following>();
    let mut builds = following.data.records(BUILDS).to_vec();
    // (`saturating_sub`: 0 when the clock was set back meanwhile.)
    put_time(&mut builds, &following.at_work, milliseconds_now().saturating_sub(following.read), language);
    if builds != following.data.records(BUILDS) {
        following.data.replace(BUILDS, builds);
        draw_if_changed(cx);
    }
}

/// The time of each run `at_work`, `passed` milliseconds after it was read. The others keep theirs.
fn put_time(builds: &mut [dry_core::Record], at_work: &[(String, u64)], passed: u64, language: &dry_core::ui::Language) {
    for build in builds {
        let Some((_, took)) = at_work.iter().find(|(id, _)| *id == build.id) else { continue };
        if let Some((_, time)) = build.values.iter_mut().find(|(name, _)| name == "time") {
            *time = shown::time_taken(took + passed, language);
        }
    }
}

/// The artifact cards of an instance kept here, as its files are at `clock`.
fn artifact_cards(files: &Looking, clock: dry_core::engine::Clock, language: &dry_core::ui::Language) -> Vec<dry_core::Record> {
    shown::artifacts(shown::On::ThisMachine, Some(&Ok(files.seen(clock))), language)
}

/// The loop that is open on the page shown.
pub fn opened(cx: &App) -> Option<String> {
    let is_there = &*cx.global::<crate::view::CurrentSource>().0.name == crate::quests::ask::PAGE;
    let following = cx.try_global::<Following>().filter(|_| is_there)?;
    following.data.records("loop-opened").first().map(|one| one.id.clone())
}

/// How many tasks and chats needed the person when it was last looked.
struct WhoNeeds(usize);

impl gpui::Global for WhoNeeds {}

/// That a model has said nothing for long, or speaks again, is in no document: where it changes how many need the
/// person, the state is read again, so that the dashboard counts as the list on every page does.
pub fn count_who_needs(cx: &mut App) {
    let Some(following) = cx.try_global::<Following>().filter(|_| !cx.has_global::<crate::view::Probe>()) else { return };
    let chats = crate::chat::ink::running(crate::chat::ink::language(cx));
    let now = crate::tasks::need_you(&following.data) + chats.iter().filter(|one| one.state == crate::running::State::NeedsYou).count();
    let before = cx.try_global::<WhoNeeds>().map_or(0, |before| before.0);
    if now != before {
        cx.set_global(WhoNeeds(now));
        cx.defer(crate::quests::show);
    }
}

/// Fill the page shown from the records as they are now, and draw the
/// window again if that changed what it shows.
fn draw_if_changed(cx: &mut App) {
    let page = cx.global::<CurrentSource>().0.fill(&cx.global::<Following>().data);
    if page != *cx.global::<CurrentSkeleton>().0 {
        cx.set_global(CurrentSkeleton(Rc::new(page)));
        cx.refresh_windows();
    }
}

/// The answer the instance's model is writing: the far server's while this
/// app is connected to one, else the one being written here.
fn written(cx: &App, id: &str) -> Option<Growing> {
    #[cfg(not(target_family = "wasm"))]
    if let Some(far) = cx.try_global::<crate::connect::Showing>().and_then(|showing| showing.far()) {
        return far.growing().remove(id);
    }
    #[cfg(target_family = "wasm")]
    if let Some(far) = crate::web::connect::far(cx) {
        return far.growing().remove(id);
    }
    growing::of(id)
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use dry_core::ui::LANGUAGES;
    use super::*;
    use crate::instances::{ENGINE, Steer, start, steer};
    use crate::store::{Files, Database, Store};
    use crate::{host, state, tools};
    use serde_json::json;
    use std::time::Instant;

    const LOCAL: &[u8] = b"Here.\n\n## endpoint\n- api: chat\n- address: http://127.0.0.1:8873/v1\n- model: small\n";

    #[test]
    fn the_time_of_a_run_at_work_goes_on_and_of_no_other() {
        let build = |id: &str| dry_core::Record { id: id.into(), values: vec![("name".into(), id.into()), ("time".into(), "2 s".into())] };
        let mut builds = [build("works"), build("waits")];
        put_time(&mut builds, &[("works".into(), 2_000)], 60_000, &LANGUAGES[0]);
        assert_eq!(builds.each_ref().map(|build| build.words("time").to_string()), ["1 min 2 s", "2 s"]);
    }

    /// A store with `helper-1` open on its page, its model asked.
    fn asking_the_model(store: &dyn Store) {
        store.write_bytes("models/local.md", LOCAL).unwrap();
        start(store, ENGINE, None, &host::offered()).unwrap();
        steer(store, "helper-1", Steer::Say("Tell me a story".into()), &host::offered()).unwrap();
        tools::call(store, "set_preferences", json!({ "page": "instance", "instance": "helper-1" })).unwrap();
    }

    /// A state folder on disk with `helper-1` open on its page, its model
    /// asked; gone when the test ends.
    struct OnDisk(std::path::PathBuf);

    impl OnDisk {
        fn new(test: &str) -> (OnDisk, Files) {
            let root = std::env::temp_dir().join(format!("dry-follow-{test}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            let store = Files::new(&root);
            asking_the_model(&store);
            (OnDisk(root), store)
        }

        /// Keep a file in `helper-1`'s own folder, as its tools would.
        fn write(&self, path: &str, text: &str) {
            let file = self.0.join("folders/helper-1").join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        }
    }

    impl Drop for OnDisk {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// 2026-11-22 14:05:30 UTC.
    const SUNDAY: dry_core::engine::Clock = dry_core::engine::Clock { unix: 1_795_356_330, offset: 0 };

    #[test]
    fn the_open_instances_artifacts_are_on_its_page_at_a_reload_with_an_empty_state_before_the_first() {
        let (disk, store) = OnDisk::new("page");
        let loaded = state::load(&store, &[]);
        assert!(loaded.data.records(ARTIFACTS).is_empty());
        assert!(loaded.looking.is_none(), "no folder yet, so nothing to look at again");
        let page = format!("{:?}", loaded.shown.as_ref().unwrap().fill(&loaded.data));
        assert!(page.contains("No artifact yet") && page.contains("Its artifacts"), "the page says there is none");

        disk.write("artifacts/plan.md", "- [ ] Tell a story\n");
        let loaded = state::load(&store, &[]);
        let cards = loaded.data.records(ARTIFACTS);
        assert_eq!((cards.len(), &*cards[0].words("name"), &*cards[0].words("kind"), &*cards[0].words("shows")), (1, "plan", "text", "- [ ] Tell a story"));
        let page = format!("{:?}", loaded.shown.as_ref().unwrap().fill(&loaded.data));
        assert!(page.contains("- [ ] Tell a story") && !page.contains("No artifact yet"), "the card is on the page");
    }

    #[test]
    fn a_change_to_an_artifact_between_two_reloads_shows_at_the_next_look() {
        let (disk, store) = OnDisk::new("look");
        disk.write("artifacts/plan.md", "- [ ] Tell a story\n");
        disk.write("artifacts/now.md", "kind: clock\n");
        disk.write("artifacts/draft.md", "kind: file\npath: story.txt\n");
        let loaded = state::load(&store, &[]);
        let files = loaded.looking.expect("the open instance is kept here, and has a folder");
        let shows = |cards: &[dry_core::Record], name: &str| cards.iter().find(|card| &*card.words("name") == name).map(|card| card.words("shows").to_string()).unwrap();
        let first = artifact_cards(&files, SUNDAY, &LANGUAGES[0]);
        assert_eq!(shows(&first, "draft"), "#### story.txt\nstory.txt: no such file.");
        assert_eq!(artifact_cards(&files, SUNDAY, &LANGUAGES[0]), first, "nothing changed, so the page is left as it is");

        // A minute passes, and a command writes the file the artifact shows: no step ended, no reload.
        disk.write("story.txt", "Once upon a time\n");
        let later = artifact_cards(&files, dry_core::engine::Clock { unix: SUNDAY.unix + 60, offset: 0 }, &LANGUAGES[0]);
        assert_ne!(later, first);
        assert_eq!(shows(&later, "draft"), "#### story.txt\nOnce upon a time");
        assert_eq!(shows(&later, "now"), "2026-11-22 Sunday 14:06 UTC");
        assert_eq!(shows(&later, "plan"), "- [ ] Tell a story");
    }

    #[test]
    fn artifacts_are_looked_at_again_only_while_the_run_goes_on() {
        let (disk, store) = OnDisk::new("goes-on");
        disk.write("artifacts/plan.md", "- [ ] Tell a story\n");
        let loaded = state::load(&store, &[]);
        assert!(goes_on(&loaded.cards, "helper-1"), "its model is asked");
        assert!(!goes_on(&loaded.cards, "helper-2"), "another instance is not the open one");
        steer(&store, "helper-1", Steer::Stop, &host::offered()).unwrap();
        let loaded = state::load(&store, &[]);
        assert!(!goes_on(&loaded.cards, "helper-1"), "stopped: nothing changes until the person acts, which is a reload");
        assert!(loaded.looking.is_some(), "the reload itself still shows them");
        assert_eq!(loaded.data.records(ARTIFACTS).len(), 1);
    }

    #[test]
    fn the_open_instance_is_followed_only_while_its_model_is_asked() {
        let store = Database::in_memory();
        asking_the_model(&store);
        let loaded = state::load(&store, &[]);
        assert_eq!(asked_now(&loaded.data, &loaded.cards).as_deref(), Some("helper-1"));
        steer(&store, "helper-1", Steer::Stop, &host::offered()).unwrap();
        let loaded = state::load(&store, &[]);
        assert_eq!(asked_now(&loaded.data, &loaded.cards), None);
    }

    /// What one look costs against one reload, on this machine:
    /// `cargo test -p dry what_a_look_costs -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn what_a_look_costs_against_a_reload() {
        let root = std::env::temp_dir().join(format!("dry-follow-{}", std::process::id()));
        let store = Files::new(&root);
        asking_the_model(&store);
        let began = Instant::now();
        let mut loaded = state::load(&store, &crate::fonts::installed());
        println!("a reload reads for {:?}", began.elapsed());
        let source = loaded.shown.clone().unwrap();
        let answer = Growing { words: "word ".repeat(4000), ..Growing::default() };
        let began = Instant::now();
        let lines = shown::with_growing(loaded.data.records(TURNS).to_vec(), Some(&answer), &LANGUAGES[0]);
        loaded.data.replace(TURNS, lines);
        let page = source.fill(&loaded.data);
        println!("a look fills the page in {:?}", began.elapsed());
        assert!(format!("{page:?}").contains("word word"));
        let _ = std::fs::remove_dir_all(&root);
    }
}
