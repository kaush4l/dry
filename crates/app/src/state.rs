//! The app's state: what it keeps between runs, in `state/`, in the folder
//! the app starts from. It lives in a store (store/): the database
//! `state/state.redb` while there is one, else one file per document in
//! `state/`. Every document the app reads is read here, every one it writes
//! is written here, and `load` is the one step that reads everything shown.
//! No GPUI here: what is read goes to the window through `main`'s `reload`.
//! The folder (`FOLDER`, `DATABASE`, `open`, `copy`) is the desktop's; in a
//! browser the store comes from `web`, and the rest reads it the same way.
//!
//! The documents: `preferences` (which theme, variation and font are
//! shown), `page` (what the page shows), `data/<place>` (the records shown
//! there) and `themes/<folder>/theme` (each
//! theme made). Each is a `Document`, read and written the same way. Each
//! instance's two documents, in `instances/<id>/`, are kept by `instances`,
//! and each terminal session's one, in `sessions/<id>/`, by `sessions`.
//!
//! A page, a component or an object saved while the app runs is kept as its
//! text, as it was written: `pages/<name>/page.md`, and a change to it
//! waiting to be confirmed beside it, `pages/<name>/pending.md`. The three
//! are read together (`ui`): a page names components and objects.

#[cfg(not(target_family = "wasm"))]
use std::path::Path;

use std::borrow::Cow;
use std::hash::{Hash, Hasher};

use std::sync::Arc;

use dry_core::models::Role;
use dry_core::pet::{self, Pet, Reactions};
use dry_core::ui::{Data, File, Place, Source, Ui};
use dry_core::{Arranged, Document, Look, LowPower, Page, PictureName, Preferences, Records, Theme, id, plain};

use crate::instances::Whole;
use crate::instances::kept::Kept;
use crate::instances::steered::Steered;
use crate::live::{self, Now};
use crate::network::Network;
use crate::components;
use crate::store::Store;
use crate::tools::may::Marks;
#[cfg(not(target_family = "wasm"))]
use crate::store::{Files, Database};

/// The state folder's name.
#[cfg(not(target_family = "wasm"))]
pub const FOLDER: &str = "state";

/// The state folder of the folder the app starts from: the memory, inside
/// the personal folder or alone (`store/personal.rs`).
#[cfg(not(target_family = "wasm"))]
pub fn folder() -> std::path::PathBuf {
    crate::store::personal::memory(Path::new(""))
}

/// On a phone, start from the app's own `Documents` folder, so `state/`
/// is `Documents/state`. The folder an iPhone app is started from is not
/// its own and cannot be written to; `$HOME` is the app's own container,
/// and its `Documents` folder is kept between runs and in backups. Called
/// once, first thing in `main`, so every later `state/` lands there.
#[cfg(target_os = "ios")]
pub fn start_in_the_apps_own_folder() -> Result<(), String> {
    let home = std::env::var_os("HOME").ok_or("the phone gave the app no HOME folder")?;
    let documents = Path::new(&home).join("Documents");
    std::fs::create_dir_all(&documents).map_err(|e| format!("{}: cannot make it: {e}", documents.display()))?;
    std::env::set_current_dir(&documents).map_err(|e| format!("{}: cannot start from it: {e}", documents.display()))
}

/// On a Mac, an app opened from the Finder is started from `/`, where it
/// cannot write: start from its own folder in `Application Support`
/// instead. Started from any other folder, as from a terminal, it stays there.
#[cfg(target_os = "macos")]
pub fn start_in_the_apps_own_folder() -> Result<(), String> {
    if std::env::current_dir().is_ok_and(|folder| folder != Path::new("/")) {
        return Ok(());
    }
    let home = std::env::var_os("HOME").ok_or("the system gave the app no HOME folder")?;
    let own = Path::new(&home).join("Library/Application Support/dry");
    std::fs::create_dir_all(&own).map_err(|e| format!("{}: cannot make it: {e}", own.display()))?;
    std::env::set_current_dir(&own).map_err(|e| format!("{}: cannot start from it: {e}", own.display()))
}

/// The database in the state folder: while it is there, the app keeps
/// everything in it, and the files are not read.
#[cfg(not(target_family = "wasm"))]
pub const DATABASE: &str = "state.redb";

/// The names documents are kept as.
pub const PREFERENCES: &str = "preferences";
pub const PAGE: &str = "page";
/// Where the window is, and how large its panes are.
pub const ARRANGED: &str = "window";
pub const THEMES: &str = "themes";
pub const THEME: &str = "theme";

/// The home page: the engine's page, and the one that shows what
/// `place_component` put on the main page (`state/page.md`). The page shown
/// when the preferences pick none is `pages::OPENING`, the dashboard.
pub const HOME: &str = crate::pages::HOME;

/// What may be saved of the UI while the app runs, as `ui/` has it: the
/// folder it goes in, and what one is called.
pub const SAVED: [(&str, &str); 4] = [("objects", "object"), ("components", "component"), ("pages", "page"), (PETS, "pet")];
/// The folder of the saved pets: not of the UI, but kept as it is.
pub const PETS: &str = "pets";

/// Where the text of the saved `name` in `folder` is kept.
pub fn ui_file(folder: &str, name: &str) -> String {
    let one = SAVED.iter().find(|(known, _)| *known == folder).map_or(folder, |(_, one)| one);
    format!("{folder}/{name}/{one}.md")
}

/// Where a change to the saved `name` in `folder` waits to be confirmed.
pub fn pending_file(folder: &str, name: &str) -> String {
    format!("{folder}/{name}/pending.md")
}

/// Something saved that has a change waiting: its kind, its name, and the
/// text it is to have (none: the change takes it away).
pub type Pending = (&'static str, String, String);

/// What tells one change that waits from another in its place, so that a
/// press on a notice keeps or drops the one it was shown for: its text, as
/// a number.
pub fn change_id(text: &str) -> String {
    let mut hasher = std::hash::DefaultHasher::new();
    text.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

fn pending(store: &dyn Store) -> Vec<Pending> {
    let waits = |folder: &str, name: &str| store.read_bytes(&pending_file(folder, name)).ok().flatten().map(|text| String::from_utf8_lossy(&text).into_owned());
    SAVED.into_iter().flat_map(|(folder, one)| store.names(folder).into_iter().filter_map(move |name| waits(folder, &name).map(|text| (one, name, text)))).collect()
}

/// The text kept as `file`, or `None` when none is.
pub fn read_text(store: &dyn Store, file: &str) -> Result<Option<String>, String> {
    match store.read_bytes(file)? {
        None => Ok(None),
        Some(bytes) => String::from_utf8(bytes).map(Some).map_err(|_| format!("{file}: not text")),
    }
}

/// Every object, component and page saved while the app runs, in name
/// order. One that cannot be read is said in `notes`, and left out.
pub fn saved_files(store: &dyn Store, notes: &mut Vec<String>) -> Vec<File> {
    let mut files = Vec::new();
    for (folder, _) in SAVED.into_iter().filter(|(folder, _)| *folder != PETS) {
        for name in store.names(folder) {
            let path = ui_file(folder, &name);
            match read_text(store, &path) {
                Ok(Some(text)) => files.push(File { folder: folder.to_string(), name, text }),
                // One taken away leaves its folder.
                Ok(None) => {}
                Err(problem) => notes.push(problem),
            }
        }
    }
    files
}

/// Everything the app can show: what ships, and what is saved in `store`,
/// read again each time, so a file added or changed by hand shows at the
/// next refresh. What cannot be used is said in `notes`. Its words are in
/// the language picked, the person's own first (`words.rs`).
pub fn ui(store: &dyn Store, notes: &mut Vec<String>) -> Ui {
    let (ui, problems) = Ui::with(&saved_files(store, notes), crate::words::spoken(store));
    notes.extend(problems);
    ui
}

/// Every pet there is to pick, by name: those that ship, those saved, then
/// none.
pub fn pet_names(store: &dyn Store) -> Vec<String> {
    let shipped = pet::SHIPPED_PETS.iter().map(|(name, _)| name.to_string());
    // One taken away leaves its folder.
    let saved = store.names(PETS).into_iter().filter(|name| matches!(read_text(store, &ui_file(PETS, name)), Ok(Some(_))));
    shipped.chain(saved).chain([pet::NO_PET.to_string()]).collect()
}

/// The pet `name`, read from its file; `None` for no pet.
pub fn pet(store: &dyn Store, name: &str) -> Result<Option<Arc<Pet>>, String> {
    if name == pet::NO_PET {
        return Ok(None);
    }
    let file = ui_file(PETS, name);
    let text = match pet::shipped(name) {
        Some(text) => Some(text.to_string()),
        None => read_text(store, &file)?,
    };
    let text = text.ok_or_else(|| format!("{name}: no pet by that name ({})", pet_names(store).join(", ")))?;
    Pet::read(&file, &text).map(|pet| Some(Arc::new(pet))).map_err(|problems| problems.join("\n"))
}

/// The store the state in `root` is kept in: its database, while there is
/// one, else its files; with what the person wrote in their personal
/// folder (`store/personal.rs`).
#[cfg(not(target_family = "wasm"))]
pub fn open(root: &Path) -> Result<Box<dyn Store>, String> {
    let database = root.join(DATABASE);
    let store: Box<dyn Store> = match database.is_file() {
        true => Box::new(Database::open(&database)?),
        false => Box::new(Files::new(root)),
    };
    let store = crate::store::personal::Personal::with(store, root);
    // The chat's model as it was kept before, once, by whoever opens the state first. What is wrong with it is
    // said, and keeps nobody from the rest.
    if let Err(problem) = crate::models::carry::over(store.as_ref()) {
        crate::report(&problem);
    }
    Ok(store)
}

/// Everything the app read from state, before anything is drawn.
pub struct Loaded {
    pub look: Look,
    pub page: Page,
    /// The records the pages show.
    pub data: Data,
    /// Every object, component and page there is.
    pub ui: Ui,
    /// What has a change waiting to be confirmed: its kind, and its name.
    pub pending: Vec<Pending>,
    /// The page the preferences pick; `None` when they pick none, or one
    /// the app does not have (a note says why).
    pub shown: Option<Arc<Source>>,
    /// The picture the look shows now; `None` when it shows none, or when
    /// the one it names cannot be read (a note says why).
    pub background: Option<Picture>,
    /// The pet picked; `None` for none, or one that cannot be read (a note
    /// says why).
    pub pet: Option<Arc<Pet>>,
    /// What the pet may react to.
    pub reactions: Reactions,
    /// When what moves is drawn less often.
    pub low_power: LowPower,
    /// The instances whose steps this app runs, oldest first: those kept
    /// in its own store, whichever set the pages show (a far server's while
    /// connected). In a browser page `reload` hands them to the page's
    /// runner; on a computer the host reads them itself (`hosting/`).
    // (`cfg_attr(..., allow(dead_code))`: read by the page and the tests.)
    #[cfg_attr(not(any(test, target_family = "wasm")), allow(dead_code))]
    pub instances: Vec<Whole>,
    /// The instances the pages show, as cards: `alerts` looks at them to
    /// see what is new.
    pub cards: Vec<dry_core::instances::Summary>,
    /// How the missions worked on here stand, for `alerts` too.
    pub missions: Vec<crate::alerts::Standing>,
    /// What the window looks at the open instance's artifacts again with,
    /// between two reloads (`follow.rs`); `None` when none is open, it runs
    /// on a far server, or it has no folder yet.
    pub looking: Option<crate::instances::seeing::Looking>,
    /// Where the pictures of the open instance are looked for, and those of each that a pane of the workspace shows.
    pub pictures: Vec<crate::instances::pictures::Place>,
    /// How the computer is asked whose missions the page shows, while it is another.
    pub missions_at: Option<crate::instances::pictures::Way>,
    /// The terminals whose bell the list of what runs shows as waiting
    /// for the person, by id: `bells` reads again when others wait.
    pub rang: Vec<String>,
    /// The keys in force: the app's own, the shown theme's, the person's.
    pub keys: Vec<dry_core::ui::keys::InForce>,
    /// The workspace: its panes and tabs as kept, without what is gone,
    /// and what each pane's shown tab is drawn from.
    pub workspace: crate::workspace::shown::Read,
    /// Where the window is, and the panes' sizes the person gave them.
    pub arranged: Arranged,
    /// How the app hears and speaks.
    pub voice: dry_core::voice::Settings,
    /// Which tools an agent may call, as the person has it.
    pub marks: Marks,
    /// Who hears, speaks and thinks, and every other there is.
    pub models: crate::models::Current,
    /// What could not be used, and why, one line each.
    pub notes: Vec<String>,
}

/// Read everything the app shows, with the instances kept in `store` and
/// the network as the store alone says it (no server runs, nothing is
/// connected): what a browser, a test and `--check`'s first read show.
// (`cfg_attr(..., allow(dead_code))`: the desktop window reads through
// `load_from`, with what it holds; the browser and the tests use this.)
#[cfg_attr(not(any(test, target_family = "wasm")), allow(dead_code))]
pub fn load(store: &dyn Store, fonts: &[String]) -> Loaded {
    load_from(store, fonts, &Kept::new(store), &Network::from_store(store), &[])
}

/// Read everything the app shows: the values first (the built-in theme,
/// then every theme made), then the preferences on top (which theme,
/// variation and font, of `fonts`), then the page (what it shows), with the
/// instances `steered` (kept here, or a far server's) and the `network`.
/// `held` are what the host holds back and why, said among the notices
/// (an instance whose result could not be kept). No window is needed, and
/// nothing is written.
pub fn load_from(store: &dyn Store, fonts: &[String], steered: &dyn Steered, network: &Network, held: &[String]) -> Loaded {
    let (themes, mut notes) = read_themes(store);
    notes.extend(held.iter().cloned());
    let mut preferences: Preferences = read_or_new(store, PREFERENCES);
    // The engine the home page shows, and the model each instance asks.
    let home_engine = crate::board::home_engine(store, &preferences);
    let own = crate::instances::models::its_own(store, &home_engine, steered.kept_here());
    let (mut look, problems) = themes.with_preferences(&preferences, fonts);
    look.language = crate::words::over(store, look.language, &mut notes);
    let page: Page = read_or_new(store, PAGE);
    let arranged: Arranged = read_or_new(store, ARRANGED);
    notes.extend(arranged.notes.iter().map(|note| format!("{ARRANGED}: {note}")));
    notes.extend(preferences.notes.iter().cloned());
    notes.extend(problems);
    notes.extend(look.missing_fonts());
    notes.extend(page.notes.iter().cloned());
    notes.extend(components::problems(&page));
    let ui = ui(store, &mut notes);
    let pending = pending(store);
    let shown = preferences.view.page.as_deref().and_then(|name| ui.page(name).cloned().map_err(|problem| notes.push(problem)).ok());
    let page_shown = shown.as_ref().map_or(crate::pages::OPENING, |page| &page.name);
    let opens = crate::pages::opens(&ui, preferences.view.opens.as_deref()).unwrap_or_else(|problem| {
        notes.push(problem);
        crate::pages::OPENING
    });
    let pets = pet_names(store);
    let named = preferences.view.pet.as_deref().unwrap_or(pet::DEFAULT_PET);
    let (pet, named) = match pet(store, named) {
        Ok(pet) => (pet, named),
        Err(problem) => {
            notes.push(problem);
            (None, pet::NO_PET)
        }
    };
    let reactions = preferences.view.reactions.as_deref().map(Reactions::named).transpose();
    let reactions = reactions.map_err(|problem| notes.push(problem)).ok().flatten().unwrap_or_default();
    let (voice, problems) = dry_core::voice::Settings::read(&preferences.voice, look.language.code);
    notes.extend(problems);
    // Who hears, speaks and thinks, and what is set of each: the voice in force is the speaker's.
    let models = crate::models::Current::read(store, &preferences, &voice.language, &mut notes);
    let voice = dry_core::models::in_force(voice, &models.values(), models.picked(Role::Listen), models.picked(Role::Speak));
    let speaks_as_the_app = preferences.voice.language.as_deref().is_none_or(|language| language == dry_core::voice::BY_LANGUAGE);
    let low_power = preferences.view.saving.as_deref().map(LowPower::named).transpose();
    let low_power = low_power.map_err(|problem| notes.push(problem)).ok().flatten().unwrap_or_default();
    let background = match look.picture(id::PICTURE_BACKGROUND) {
        None => None,
        Some(name) => picture(store, &look.current().name, name).map_err(|problem| notes.push(problem)).ok(),
    };
    // The steps of the instances kept here run while a far server's are
    // shown: that server's own run there, and this app's server may serve
    // these to its own clients.
    let instances = crate::instances::all(store, &mut notes);
    let shown_instances = shown_all(steered);
    // (A run started on a far server is known here a moment after the start: until
    // one is picked, the newest of the engine shown is the open one.)
    if preferences.view.instance.is_none() && !steered.kept_here() {
        let engine = crate::board::home_engine(store, &preferences);
        preferences.view.instance = shown_instances.iter().rfind(|shown| shown.instance.engine == engine).map(|shown| shown.instance.id.clone());
    }
    let opened = preferences.view.instance.as_deref();
    let answered_by = opened.map(|id| steered.answered_by(id)).unwrap_or_default();
    let known_here = opened.and_then(|id| steered.known_here(id));
    let cards: Vec<dry_core::instances::Summary> = shown_instances.iter().map(|shown| shown.instance.clone()).collect();
    // The open instance's artifacts as they are now. Only of one kept
    // here (`known_here`): a far server's files are not this machine's.
    let open_here = known_here.as_ref().and(opened).and_then(|id| instances.iter().find(|whole| whole.instance.id == id));
    let (artifacts, looking) = match open_here {
        Some(whole) => {
            let (seen, looking) = crate::instances::seeing::for_page(store, &whole.instance, &cards);
            (Some(seen), looking)
        }
        None => (opened.and_then(crate::instances::pictures::seen_there).map(Ok), None),
    };
    let pictures_of = |id: &str| match steered.known_here(id).and(instances.iter().find(|whole| whole.instance.id == id)) {
        Some(whole) => crate::instances::pictures::Place::of(store, &whole.instance),
        None => steered.pictures_of(id),
    };
    let may_start = steered.may_start();
    let marks = Marks::read(store);
    notes.extend(marks.notes());
    let agents_work = crate::place::wish(store).map_err(|problem| notes.push(problem)).unwrap_or_default();
    let sessions = crate::sessions::shown::Shown::read(store, preferences.view.session.as_deref(), &mut notes);
    // (A far server's missions are worked on there.)
    let missions_at = (!steered.kept_here()).then(|| steered.pictures_of("")).flatten().and_then(|place| match place.at {
        crate::instances::pictures::At::There(way) => Some(way),
        crate::instances::pictures::At::Here { .. } => None,
    });
    let quests = if missions_at.is_some() { crate::quests::far::shown(look.language) } else { crate::quests::read(store, &models, look.language, &mut notes) };
    // (Read whichever page is picked: it may be the one asked for at the start, or a tab of the workspace.)
    let parts = crate::parts::Shown::of(store, &crate::parts::Opened::read(store), look.language);
    // The keys in force: a file of the person's that cannot be used is said.
    let keys = crate::keys::in_force(store, &look.current().name, &mut notes);
    // The prompt is read when a terminal opens; what is wrong with it is said here.
    crate::prompt::in_use(store, &mut notes);
    // The workspace's layout, and the records of what its panes show:
    // of the instances shown, where they run.
    let on = match &network.link.link {
        dry_core::instances::Link::Here => crate::instances::shown::On::ThisMachine,
        _ => crate::instances::shown::On::Server(if network.link.name.is_empty() { "the server" } else { &network.link.name }),
    };
    let workspace = crate::workspace::shown::read(crate::workspace::shown::From { store, steered, ui: &ui, shown: &shown_instances, on, wholes: &instances, cards: &cards, language: look.language }, &mut notes);
    let in_panes = workspace.held.iter().filter(|(thing, _)| thing.kind == crate::workspace::Kind::Instance).map(|(thing, _)| thing.id.as_str());
    let mut looked_at: Vec<&str> = opened.into_iter().chain(in_panes).collect();
    looked_at.sort_unstable();
    looked_at.dedup();
    let pictures = looked_at.into_iter().filter_map(pictures_of).collect();
    // Last, so what could not be used above is among the notices.
    let now = Now {
        ui: &ui,
        look: &look,
        page: page_shown,
        opens,
        pet: named,
        pets: &pets,
        reactions,
        low_power,
        pending: &pending,
        notes: &[],
        instances: &shown_instances,
        opened,
        answered_by: &answered_by,
        known_here: known_here.as_ref(),
        models: &crate::instances::models::to_ask(store),
        new_asks: &crate::instances::models::the_apps(store),
        may_start,
        network,
        kept: &store.all(),
        artifacts: artifacts.as_ref(),
        sessions: &sessions,
        keys: &keys,
        workspace: &workspace.layout,
        // A far server starts its own engines, not those kept here.
        engines: &crate::instances::engines(steered.kept_here().then_some(store)),
        engine: &home_engine,
        own: own.as_ref(),
        asks: &instances.iter().map(|whole| (whole.instance.id.clone(), whole.instance.model.clone())).collect::<Vec<_>>(),
        agents_work: &agents_work,
        marks: &marks,
        voice: &voice,
        voices: &crate::voice::names_of(models.picked(Role::Speak), &voice.language, voice.voice.as_deref().unwrap_or_default()),
        who: &models,
        speaks_as_the_app,
        quests: &quests,
        chats: &crate::chat::ink::running_in(store, look.language),
        own_tools: &if missions_at.is_some() { crate::tools::own::far::records() } else { crate::tools::own::records(store, look.language) },
        pictures: &opened.map(|id| crate::instances::pictures::records(id, look.language)).unwrap_or_default(),
        parts: &parts,
    };
    let data = shown_data(store, now, &mut notes);
    let rang = sessions.rang;
    let missions = if missions_at.is_some() { Vec::new() } else { crate::alerts::of_missions(store) };
    Loaded { look, page, data, ui, pending, shown, background, pet, reactions, low_power, instances, cards, missions, looking, pictures, missions_at, rang, keys, workspace, arranged, voice, marks, models, notes }
}

/// Every instance `steered`, oldest first, with its run, as a page shows it.
fn shown_all(steered: &dyn Steered) -> Vec<dry_core::instances::Shown> {
    let mut shown = Vec::new();
    for card in steered.list() {
        // One gone between the list and here is left out until the next read.
        if let Some(one) = steered.open(&card.id) {
            shown.push(one);
        }
    }
    shown
}

/// The records the pages show `now`: each place's own (those it
/// ships, then those kept), then the shown theme's, then the live places,
/// which read the look and the rest. What cannot be used goes in `notes`.
pub fn shown_data(store: &dyn Store, now: Now, notes: &mut Vec<String>) -> Data {
    crate::quests::shows(now.quests);
    let mut data = Data::new(now.ui, |place| {
        let mut kept: Records = read_or_new(store, &data_name(place));
        notes.append(&mut kept.notes);
        // One that does not fit is said, and left out.
        kept.records.retain(|record| match place.check(&record.values) {
            // A shipped one that was removed.
            Err(_) if record.values.is_empty() => true,
            Ok(()) => true,
            Err(problem) => {
                notes.push(format!("[{}] {problem}", record.id));
                false
            }
        });
        kept.records
    });
    // The shown theme's own records, after each place's: shown, never kept.
    data.add_theme(&now.look.current().name);
    data.count_days(now.ui, &chrono::Local::now().format("%Y-%m-%d").to_string());
    let now = Now { notes, ..now };
    data.fill_live(now.ui, |place, data| live::records(place, now, data));
    data
}

/// The name the records of `place` are kept as.
pub fn data_name(place: &Place) -> String {
    format!("data/{}", place.name)
}

/// A picture of a theme, with the bytes to decode.
pub struct Picture {
    pub theme: String,
    pub name: PictureName,
    pub bytes: Cow<'static, [u8]>,
}

/// The picture `name` of the theme `theme`: the person's, from the store, in
/// `themes/<folder>`; else the one that is compiled in (borrowed) with a
/// theme the app ships.
/// A picture that is not there, or cannot be read, is an error saying so.
pub fn picture(store: &dyn Store, theme: &str, name: PictureName) -> Result<Picture, String> {
    let folder = format!("{THEMES}/{}", plain(theme));
    // The store lists leftovers too (`x.jpg.next`): only a file named as a
    // picture counts.
    let file = store.files(&folder).into_iter().find(|file| PictureName::from_file(file) == Ok(name));
    let kept = match file {
        None => None,
        Some(file) => store.read_bytes(&format!("{folder}/{file}")).map_err(|problem| format!("{theme}: {name}: {problem}"))?.map(Cow::Owned),
    };
    let shipped = || dry_core::shipped_pictures(theme).iter().find(|&&(file, _)| PictureName::from_file(file) == Ok(name)).map(|&(_, bytes)| Cow::Borrowed(bytes));
    let bytes = kept.or_else(shipped);
    let bytes = bytes.ok_or_else(|| format!("{theme}: {name}: not in the theme's folder"))?;
    Ok(Picture { theme: theme.to_string(), name, bytes })
}

/// The document kept as `name`, read as a `D`, with what could not be read
/// in its notes, and the format it is kept in (a file's); `None` when no
/// such document is kept.
pub fn read<D: Document>(store: &dyn Store, name: &str) -> Option<(D, Option<String>)> {
    let found = store.read(name)?;
    let mut document = D::from_tree(found.tree);
    // What the store could not read comes first, as it came first.
    document.notes().splice(0..0, found.notes);
    Some((document, found.format))
}

/// As `read`, or a new, empty `D` when none is kept.
pub fn read_or_new<D: Document>(store: &dyn Store, name: &str) -> D {
    read(store, name).map(|(document, _)| document).unwrap_or_default()
}

/// A document read to be changed and kept again: refused when it has
/// anything this app cannot read, so keeping it again loses nothing.
pub fn changeable<D: Document>(mut document: D) -> Result<D, String> {
    match document.notes().is_empty() {
        true => Ok(document),
        false => Err(document.notes().join("\n")),
    }
}

/// Keep a document as `name`, whole. `format`: a new file's, when the store
/// is files.
pub fn write<D: Document>(store: &dyn Store, name: &str, format: Option<&str>, document: &D) -> Result<(), String> {
    store.write(name, format, &document.to_tree(), &document.defaults())
}

/// The name the theme in `folder` is kept as: `themes/<folder>/theme`.
pub fn theme_name(folder: &str) -> String {
    format!("{THEMES}/{folder}/{THEME}")
}

/// Every theme the app knows, shown as built in: those it ships (the
/// default first), then each theme kept, in folder order. One in the folder of
/// a shipped theme (`themes/cat`) stands in its place. Any other kept theme
/// whose name is one already known is not shown (the first keeps the
/// name), and says so.
pub fn read_themes(store: &dyn Store) -> (Look, Vec<String>) {
    let mut themes = Theme::built_in();
    let mut notes = Vec::new();
    for folder in store.names(THEMES) {
        let Some((mut theme, _)) = read_theme(store, &folder) else { continue };
        // In the folder of one that ships, it stands in its place.
        if let Some(shipped) = themes.iter_mut().take(Theme::built_in().len()).find(|shipped| plain(&shipped.name) == folder) {
            theme.name = std::mem::take(&mut shipped.name);
            *shipped = theme;
            continue;
        }
        match themes.iter().any(|known| plain(&known.name) == plain(&theme.name)) {
            true => notes.push(format!("{}: {}: a theme by that name is already shown, so this one is not", theme_name(&folder), theme.name)),
            false => themes.push(theme),
        }
    }
    (Look::new(themes), notes)
}

/// The theme in `folder`, named after the folder when it gives no name,
/// and the format it is kept in; `None` when there is none.
pub fn read_theme(store: &dyn Store, folder: &str) -> Option<(Theme, Option<String>)> {
    let (mut theme, format) = read::<Theme>(store, &theme_name(folder))?;
    if theme.name.is_empty() {
        theme.name = folder.to_string();
    }
    Some((theme, format))
}

/// What is in the state's folder and is not the app's state: the files of
/// the instances' own work, the chat's data (it stays in that folder, in the
/// store that `chat/store.md` names), the web build that is served, what the
/// host running now says of itself, and the database. All else is copied.
#[cfg(not(target_family = "wasm"))]
const NOT_STATE: [&str; 7] = ["folders/", "chat/", "web/", "host.json", "host.log", "running.lock", DATABASE];

/// Of what is copied as it is, what others on this machine may not read: keys, tokens.
#[cfg(not(target_family = "wasm"))]
const PRIVATE: [&str; 2] = ["server/", "client/"];

/// Copy everything from one store into another: the preferences, the
/// page, the records, each theme and its pictures, what is saved of the UI,
/// then all else the store has, as it is and under the same name, so the
/// other store holds the same. What is new is copied without being named
/// here; what is not state is (`NOT_STATE`). Stops at the first document holding anything this
/// app cannot read, so a copy never loses part of one; those before it are
/// copied. Says how many were. The desktop's `--copy-to`.
#[cfg(not(target_family = "wasm"))]
pub fn copy(from: &dyn Store, to: &dyn Store) -> Result<usize, String> {
    let written = crate::workspace::written::NAME;
    let mut copied = copy_one::<Preferences>(from, to, PREFERENCES)? + copy_one::<Page>(from, to, PAGE)? + copy_one::<Arranged>(from, to, ARRANGED)?;
    copied += copy_one::<crate::workspace::written::Written>(from, to, written)?;
    let every = from.all();
    // (A file's name says its format too: `data/projects.md`.)
    let document = |name: &str| if dry_core::readable(name).is_ok() { name.rsplit_once('.').map_or(name, |(stem, _)| stem).to_string() } else { name.to_string() };
    let mut records: Vec<String> = every.iter().map(|entry| document(&entry.name)).filter(|name| name.starts_with("data/")).collect();
    records.dedup();
    for name in &records {
        copied += copy_one::<Records>(from, to, name)?;
    }
    for folder in from.names(THEMES) {
        copied += copy_one::<Theme>(from, to, &theme_name(&folder))?;
        copied += copy_pictures(from, to, &format!("{THEMES}/{folder}"))?;
    }
    for (folder, _) in SAVED {
        for name in from.names(folder) {
            for file in [ui_file(folder, &name), pending_file(folder, &name)] {
                let Some(bytes) = from.read_bytes(&file)? else { continue };
                to.write_bytes(&file, &bytes)?;
                copied += 1;
            }
        }
    }
    let is_copied = |name: &str| [PREFERENCES, PAGE, ARRANGED, written].contains(&&*document(name)) || SAVED.iter().map(|(folder, _)| *folder).chain([THEMES, "data"]).any(|folder| name.starts_with(&format!("{folder}/")));
    for entry in every {
        // (`.next`: a file whose writing was cut off.)
        if NOT_STATE.iter().any(|other| entry.name.starts_with(other)) || is_copied(&entry.name) || entry.name.ends_with(".next") {
            continue;
        }
        let Some(bytes) = from.read_bytes(&entry.name)? else { continue };
        // (`before/`: what files of the person's held before an instance changed them.)
        match PRIVATE.iter().any(|private| entry.name.starts_with(private)) || entry.name.contains("/before/") {
            true => to.write_private(&entry.name, &bytes)?,
            false => to.write_bytes(&entry.name, &bytes)?,
        }
        copied += 1;
    }
    Ok(copied)
}

/// Copy a theme folder's pictures, whole. Only files named as a picture
/// are taken: a leftover temp file is not one. Says how many were.
#[cfg(not(target_family = "wasm"))]
fn copy_pictures(from: &dyn Store, to: &dyn Store, folder: &str) -> Result<usize, String> {
    let mut copied = 0;
    for file in from.files(folder).iter().filter(|file| dry_core::PictureName::from_file(file).is_ok()) {
        let name = format!("{folder}/{file}");
        let Some(bytes) = from.read_bytes(&name)? else { continue };
        to.write_bytes(&name, &bytes)?;
        copied += 1;
    }
    Ok(copied)
}

/// Copy one document, read as a `D` so it is kept the way a `D` is (in a
/// file, with its defaults as comments). 1 when it was there, else 0.
#[cfg(not(target_family = "wasm"))]
fn copy_one<D: Document>(from: &dyn Store, to: &dyn Store, name: &str) -> Result<usize, String> {
    let Some((document, format)) = read::<D>(from, name) else { return Ok(0) };
    let document = changeable(document).map_err(|problem| format!("{name}: {problem}"))?;
    write(to, name, format.as_deref(), &document)?;
    Ok(1)
}

// They use the disk or the OS, so they run on the desktop only.
#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;
    use crate::tools;
    use dry_core::{Change, Picks, Placed, Region};
    use serde_json::{Value, json};

    /// What the tools would keep: a theme, the preferences and a page.
    fn fill(store: &dyn Store) {
        let mut theme = Theme::new("Ocean");
        theme.set_values(&[Change::new("dark", "color-accent", "#409CFF")]).unwrap();
        write(store, &theme_name("ocean"), Some("toml"), &theme).unwrap();
        let look = Picks { theme: Some("Ocean".to_string()), font: Some("Menlo".to_string()), ..Picks::default() };
        write(store, PREFERENCES, None, &Preferences { look, ..Preferences::default() }).unwrap();
        let tag = Placed { id: "hello".to_string(), component: "tag".to_string(), data: vec![("text".to_string(), "Hi".to_string())], region: Region::Content };
        write(store, PAGE, None, &Page { components: vec![tag], notes: Vec::new() }).unwrap();
        store.write_bytes("themes/ocean/sea.jpg", b"pixels").unwrap();
    }

    /// What `load` reads, as one line, the same whatever keeps it.
    fn shown(store: &dyn Store) -> String {
        let loaded = load(store, &["Menlo".to_string()]);
        let look = &loaded.look;
        let page: Vec<&str> = loaded.page.components.iter().map(|placed| placed.data("text")).collect();
        format!("{} {} {} {page:?} {:?}", look.current().name, look.variation_name(), look.font(), loaded.notes)
    }

    #[test]
    fn a_shipped_themes_picture_is_the_compiled_in_bytes_borrowed() {
        let store = Database::in_memory();
        let name = PictureName::new("pebbles-dark").unwrap();
        let found = picture(&store, "Cat", name).unwrap();
        let (_, shipped) = dry_core::shipped_pictures("Cat").iter().find(|&&(file, _)| file == "pebbles-dark.jpg").unwrap();
        assert!(matches!(found.bytes, Cow::Borrowed(_)));
        assert_eq!(&*found.bytes, *shipped);
    }

    #[test]
    fn a_database_keeps_what_files_keep_and_both_copy_into_the_other() {
        let root = std::env::temp_dir().join(format!("dry-stores-{}", std::process::id()));
        let files = Files::new(&root);
        fill(&files);
        let expected = "Ocean light Menlo [\"Hi\"] []";
        assert_eq!(shown(&files), expected);

        let database = Database::in_memory();
        assert_eq!(copy(&files, &database).unwrap(), 4);
        assert_eq!(shown(&database), expected);
        assert_eq!(database.read_bytes("themes/ocean/sea.jpg"), Ok(Some(b"pixels".to_vec())));

        // Back to files from nothing: the same, and written as a person reads it.
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(copy(&database, &files).unwrap(), 4);
        let shown_again = shown(&files);
        let picture = files.read_bytes("themes/ocean/sea.jpg");
        let theme_file = std::fs::read_to_string(root.join("themes/ocean/theme.md")).unwrap_or_default();
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(shown_again, expected);
        assert_eq!(picture, Ok(Some(b"pixels".to_vec())));
        assert!(theme_file.contains("- color-accent: #409CFF"), "{theme_file}");
    }

    /// The instances, the endpoint files and what the server and client hold
    /// are copied as they are, under the same names: a database is laid out
    /// as the folder is.
    #[cfg(unix)]
    #[test]
    fn what_is_kept_whole_is_copied_under_the_same_names() {
        use std::os::unix::fs::PermissionsExt;
        let whole = [
            ("instance-versions.txt", "1"),
            ("instances/helper-1/before/1.txt", "was"),
            ("instances/helper-1/run.json", "{}"),
            ("models/local.md", "Here."),
            ("server/key.der", "secret"),
            ("session-numbers.txt", "2"),
            ("sessions/shell-2/session.json", "{}"),
        ];
        let root = std::env::temp_dir().join(format!("dry-whole-{}", std::process::id()));
        let (files, database) = (Files::new(&root), Database::in_memory());
        for (name, text) in whole {
            files.write_bytes(name, text.as_bytes()).unwrap();
        }
        files.write_bytes("folders/helper-1/main.rs", b"an instance's own work is not state").unwrap();
        assert_eq!(copy(&files, &database).unwrap(), whole.len());
        let names = |store: &dyn Store| store.all().into_iter().map(|entry| entry.name).collect::<Vec<_>>();
        assert_eq!(names(&database), whole.map(|(name, _)| name));

        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(copy(&database, &files).unwrap(), whole.len());
        let (again, back) = (names(&files), files.read_bytes("instances/helper-1/before/1.txt"));
        let mode = |name: &str| std::fs::metadata(root.join(name)).unwrap().permissions().mode() & 0o777;
        let modes = (mode("server/key.der"), mode("instances/helper-1/before/1.txt"));
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(again, whole.map(|(name, _)| name));
        assert_eq!(back, Ok(Some(b"was".to_vec())));
        assert_eq!(modes, (0o600, 0o600), "a key copied out of a database is still private");
    }

    /// Everything the state keeps is there after a copy, whichever way: each
    /// document says the same, each file has the same bytes, one that no
    /// code names yet too. What is no state stays where it is.
    #[test]
    fn everything_the_state_keeps_survives_a_copy() {
        let root = std::env::temp_dir().join(format!("dry-everything-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (files, database, again) = (Files::new(&root.join("one")), Database::in_memory(), Files::new(&root.join("two")));
        fill(&files);
        write(&files, ARRANGED, None, &Arranged::default()).unwrap();
        write(&files, crate::workspace::written::NAME, None, &crate::workspace::written::Written { layout: crate::workspace::sample(2), notes: Vec::new() }).unwrap();
        // Records of an object that is there, and of one that was taken away.
        for place in ["data/projects", "data/gone"] {
            let one = dry_core::Record { id: "one".to_string(), values: vec![("title".to_string(), "Boat".to_string())] };
            write(&files, place, None, &Records { records: vec![one], notes: Vec::new() }).unwrap();
        }
        for (folder, _) in SAVED {
            files.write_bytes(&ui_file(folder, "mine"), b"as it is").unwrap();
            files.write_bytes(&pending_file(folder, "mine"), b"as it may be").unwrap();
        }
        for name in [
            "agents-files.json", crate::place::WISH, "client/server.json", "engines/adder.md", "environments.json", "instance-versions.txt", "instances/helper-1/before/1.txt", "instances/helper-1/run.json",
            crate::keys::FILE, "machines/hosts.md", "models/local.md", crate::prompt::FILE, "quest-instances.json", "server/key.der", "session-numbers.txt", "sessions/shell-2/session.json", "of-tomorrow/new.json", "words/es.md",
        ] {
            files.write_bytes(name, name.as_bytes()).unwrap();
        }
        let kept = |store: &dyn Store| -> Vec<(String, Vec<u8>)> { store.all().into_iter().map(|entry| (entry.name.clone(), store.read_bytes(&entry.name).unwrap().unwrap_or_default())).collect() };
        let before = kept(&files);
        for name in NOT_STATE {
            files.write_bytes(&if name.ends_with('/') { format!("{name}one.txt") } else { name.to_string() }, b"no state").unwrap();
        }
        assert_eq!(copy(&files, &database).unwrap(), before.len());
        assert_eq!(copy(&database, &again).unwrap(), before.len());
        // (The database keeps no format, so the theme comes back as Markdown.)
        let names = |kept: &[(String, Vec<u8>)]| kept.iter().map(|(name, _)| name.replace(".toml", ".md")).collect::<Vec<_>>();
        let after = kept(&again);
        assert_eq!(names(&after), names(&before));
        for ((name, was), (_, is)) in before.iter().zip(&after).filter(|((name, _), _)| !name.ends_with(".toml")) {
            assert_eq!(String::from_utf8_lossy(is), String::from_utf8_lossy(was), "{name}");
        }
        assert_eq!(read_theme(&again, "ocean").unwrap().0, read_theme(&files, "ocean").unwrap().0);
        // Over files that are there already, records take the order they are copied in.
        let record = |id: &str| dry_core::Record { id: id.to_string(), values: vec![("title".to_string(), id.to_string())] };
        for (store, order) in [(&files as &dyn Store, ["a", "b"]), (&database, ["b", "a"])] {
            write(store, "data/projects", None, &Records { records: order.map(record).to_vec(), notes: Vec::new() }).unwrap();
        }
        copy(&database, &files).unwrap();
        assert_eq!(read_or_new::<Records>(&files, "data/projects").records, ["b", "a"].map(record));
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// A page that has a component more than once, kinds interleaved, keeps
    /// every one and their order in a Markdown file, a TOML file and the
    /// database, and a person's own `page.md` with repeated headers reads.
    #[test]
    fn a_page_keeps_repeated_and_interleaved_components_in_every_store() {
        let text = "## card\n- title: One\n- text: a\n\n## input\n- placeholder: Name\n\n## card\n- text: b\n\n## card\n- id: last\n- text: c\n";
        let root = std::env::temp_dir().join(format!("dry-page-repeats-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let shown = |page: &Page| -> Vec<String> { page.components.iter().map(|placed| format!("{}:{}:{}", placed.id, placed.component, placed.data("text"))).collect() };
        let expected = ["card-1:card:a", "input-1:input:", "card-2:card:b", "last:card:c"];

        // A hand-written file.
        let files = Files::new(&root);
        files.write_bytes("page.md", text.as_bytes()).unwrap();
        let (page, _) = read::<Page>(&files, PAGE).unwrap();
        assert!(page.notes.is_empty(), "{:?}", page.notes);
        assert_eq!(shown(&page), expected);

        // Written again in each store, each in its own format, and read back.
        let database = Database::in_memory();
        for (name, format, store) in [("md", Some("md"), &files as &dyn Store), ("toml", Some("toml"), &Files::new(&root.join("toml"))), ("database", None, &database)] {
            write(store, PAGE, format, &page).unwrap();
            let (again, _) = read::<Page>(store, PAGE).unwrap();
            assert_eq!(again, page, "{name}");
        }
        let written = std::fs::read_to_string(root.join("page.md")).unwrap();
        let toml = std::fs::read_to_string(root.join("toml/page.toml")).unwrap();
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(written.matches("## card").count(), 3, "{written}");
        assert!(written.contains("- id: last") && !written.contains("- id: card-"), "{written}");
        assert!(toml.contains("[\"card#2\"]"), "{toml}");
    }

    /// The shipped themes come first and keep their names: a kept theme
    /// named as one of them is not shown, and the notes say so.
    #[test]
    fn a_kept_theme_named_as_a_shipped_one_is_noted_not_shown() {
        let store = Database::in_memory();
        let mut copy = Theme::new("terminal");
        copy.set_values(&[Change::new("dark", "color-accent", "#FF0000")]).unwrap();
        write(&store, &theme_name("old-terminal"), None, &copy).unwrap();
        write(&store, &theme_name("mine"), None, &Theme::new("Mine")).unwrap();

        let (look, notes) = read_themes(&store);
        let names: Vec<&str> = look.themes.iter().map(|theme| theme.name.as_str()).collect();
        assert_eq!(names, ["Default", "Abyss", "Admin", "Bolt", "Cat", "Corporate", "Cosmic", "Terminal", "Mine"]);
        assert_eq!(notes, ["themes/old-terminal/theme: terminal: a theme by that name is already shown, so this one is not"]);
        assert_eq!(look.themes[4], Theme::built_in()[4], "the shipped one is shown");
    }

    #[test]
    fn a_document_with_anything_unreadable_is_not_copied() {
        let database = Database::in_memory();
        database.write(PREFERENCES, None, &serde_json::json!({ "look": { "size": "big" } }), &serde_json::Value::Null).unwrap();
        let root = std::env::temp_dir().join(format!("dry-stores-refused-{}", std::process::id()));
        let refused = copy(&database, &Files::new(&root)).unwrap_err();
        let left = root.exists();
        assert_eq!(refused, "preferences: [look] size: not used");
        assert!(!left, "nothing written");
    }

    #[test]
    fn the_shown_picture_comes_from_its_theme_folder() {
        let root = std::env::temp_dir().join(format!("dry-picture-{}", std::process::id()));
        let store = Files::new(&root);
        let mut cat: Value = serde_json::from_str(&tools::call(&store, "share_theme", json!({ "theme": "Cat" })).unwrap()).unwrap();
        cat["name"] = json!("My Cat");
        tools::call(&store, "save_theme", cat).unwrap();
        tools::call(&store, "set_preferences", json!({ "theme": "My Cat", "variation": "dark" })).unwrap();
        let shipped = dry_core::shipped_pictures("Cat").iter().find(|(file, _)| *file == "pebbles-dark.jpg").unwrap().1;

        let shown = load(&store, &[]).background.unwrap();
        assert_eq!((shown.theme.as_str(), shown.name.as_str(), &*shown.bytes), ("My Cat", "pebbles-dark", shipped));

        store.remove_bytes("themes/my-cat/pebbles-dark.jpg").unwrap();
        let loaded = load(&store, &[]);
        assert!(loaded.background.is_none());
        assert!(loaded.notes.contains(&"My Cat: pebbles-dark: not in the theme's folder".to_string()), "{:?}", loaded.notes);
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// A far server's instances: a fixed set, steered as a connected app steers.
    struct Far(dry_core::instances::fixture::Still);

    impl dry_core::instances::Instances for Far {
        fn list(&self) -> Vec<dry_core::instances::Summary> {
            self.0.list()
        }
        fn open(&self, id: &str) -> Option<dry_core::instances::Shown> {
            self.0.open(id)
        }
        fn act(&self, action: dry_core::instances::Action) -> Result<String, dry_core::remote::Problem> {
            self.0.act(action)
        }
        fn version(&self) -> u64 {
            self.0.version()
        }
        fn status(&self) -> dry_core::instances::Status {
            self.0.status()
        }
    }

    impl Steered for Far {
        fn may_start(&self) -> bool {
            false
        }
        fn start(&self, _engine: &str, _model: Option<&str>, _words: Option<&str>, _begin: &dry_core::instances::Begin) -> Result<String, String> {
            Err("not here".to_string())
        }
    }

    #[test]
    fn with_none_picked_the_newest_of_the_engine_shown_is_the_open_one_of_a_far_server() {
        let far = Far(dry_core::instances::fixture::Still::new(vec![dry_core::instances::fixture::asking()]));
        let engine = dry_core::instances::fixture::asking().instance.engine;
        let store = Database::in_memory();
        tools::call_on(&store, &far, "set_preferences", json!({ "engine": engine, "instance": "" })).unwrap();
        let open = |steered: &dyn Steered| load_from(&store, &[], steered, &Network::from_store(&store), &[]).data.records("engine-runs").iter().filter(|run| run.some("open").is_some()).count();
        assert_eq!((open(&far), open(&Kept::new(&store))), (1, 0), "here a new run is picked by its start");
    }

    #[test]
    fn a_far_servers_instance_is_not_given_another_model_from_here() {
        let far = Far(dry_core::instances::fixture::Still::new(vec![dry_core::instances::fixture::asking()]));
        let refused = tools::call_on(&Database::in_memory(), &far, "change_model", json!({ "id": "i1", "model": "local" })).unwrap_err();
        assert_eq!(refused, "i1: runs on a server, which picks the model it asks: change it there.");
        assert_eq!(far.known_here("i1"), None, "nor is its folder or what it changed known");
    }

    #[test]
    fn the_instances_kept_here_keep_running_while_connected_to_another_server() {
        let store = Database::in_memory();
        store.write_bytes("models/local.md", b"Here.\n\n## endpoint\n- api: chat\n- address: http://127.0.0.1:8873/v1\n- model: small\n").unwrap();
        let offered = crate::host::offered();
        crate::instances::start(&store, crate::instances::ENGINE, None, &offered).unwrap();
        crate::instances::steer(&store, "helper-1", crate::instances::Steer::Say("Hi".into()), &offered).unwrap();
        let far = Far(dry_core::instances::fixture::Still::new(vec![dry_core::instances::fixture::asking()]));
        let loaded = load_from(&store, &[], &far, &Network::from_store(&store), &[]);
        let run_here: Vec<&str> = loaded.instances.iter().map(|whole| whole.instance.id.as_str()).collect();
        assert_eq!(run_here, ["helper-1"], "this app's own still run");
        let shown: Vec<&str> = loaded.data.records("instances").iter().map(|card| card.id.as_str()).collect();
        assert_eq!(shown, ["i1"], "the far server's are shown");
        assert_eq!(crate::instances::jobs(&loaded.instances, &[]).start.len(), 1, "and its next step starts");
    }
}
