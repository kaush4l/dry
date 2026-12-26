//! pictures.rs: the pictures that a run, or a tool of its, writes in its folder, as they come: the page of a run
//! shows the newest large and those before it beside each other. Any engine's: nobody has to say that one is there.
//!
//! ```text
//!   the open run ─► Place::of: its folder ─► look, now and then, on a thread of its own (`follow.rs`)
//!                                              │ each file that is new, or was written anew, and is whole
//!                                              ▼
//!                   HELD: the last few of each run, by the time they were written ─► newest, earlier: the records
//!                                              ▲
//!                   an `image` whose source is `made:…` (`crate::pictures`) is drawn from it
//! ```
//!
//! A picture that is written over is another picture: what it was before stays among the earlier ones, while the app
//! runs. Of a run on another computer they are asked of it, each once (`At::There`), and with them the texts it keeps
//! in front of itself. One that is half written cannot be read to its end, so it is not taken yet, and nothing broken is ever shown.

use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::SystemTime;

use chrono::TimeZone as _;
use dry_core::Record;
use dry_core::engine::Seen;
use dry_core::instances::Drawn;
use dry_core::remote::Problem;
use dry_core::ui::{Language, word};
use gpui::Image;

/// The most that are kept of one run: the newest.
const MOST: usize = 12;
/// Of how many runs they are held. One that is let go of is read again when it is looked at.
const MOST_RUNS: usize = 6;
/// How a source names one of them.
const SOURCE: &str = "made:";
/// The largest file that is read.
const MOST_BYTES: u64 = 40 * 1024 * 1024;
/// The largest that is sent to another computer: its answer in base64 is a third longer.
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
const MOST_SENT: usize = 5 * 1024 * 1024;
/// How deep and how many files are looked at: a folder may be a whole project.
const DEEPEST: usize = 4;
const MOST_FILES: usize = 4_000;
/// The folders in which nobody makes a picture to be looked at.
const PASSED_BY: [&str; 4] = ["node_modules", "target", "venv", "__pycache__"];

struct Made {
    /// By what it shows and its name.
    key: String,
    /// Where it is in the folder.
    name: String,
    /// When it was written, in milliseconds since 1970.
    at: u64,
    picture: Arc<Image>,
}

/// What a file was when it was last looked at.
type Written = (SystemTime, u64);

#[derive(Default)]
struct Held {
    /// Oldest first.
    made: Vec<Made>,
    /// Of one on another computer: the texts it keeps in front of itself, as they were when last asked for.
    seen: Option<Seen>,
    /// Each file that was looked at, so that it is read again only once it changed.
    looked_at: BTreeMap<PathBuf, Written>,
}

/// By the run's id.
static HELD: Mutex<BTreeMap<String, Held>> = Mutex::new(BTreeMap::new());

fn held() -> MutexGuard<'static, BTreeMap<String, Held>> {
    HELD.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Where the pictures of one run are looked for.
#[derive(Clone)]
pub struct Place {
    pub id: String,
    pub at: At,
}

#[derive(Clone)]
pub enum At {
    /// A folder of this computer's. Of one of the person's, only what was written since the run began.
    #[cfg_attr(target_family = "wasm", allow(dead_code))]
    Here { folder: PathBuf, since: Option<SystemTime> },
    /// The computer whose run it is.
    There(Way),
}

/// How the other computer is asked: a page of its own by its token, a window by its line.
#[cfg(target_family = "wasm")]
pub type Way = String;
#[cfg(not(target_family = "wasm"))]
pub type Way = dry_client::Line;

impl Place {
    /// None for a run that has no folder on this computer.
    #[cfg(not(target_family = "wasm"))]
    pub fn of(store: &dyn crate::store::Store, instance: &super::Instance) -> Option<Place> {
        let state = store.state_folder()?;
        let own = || state.join(super::folder(&instance.id));
        let began = || std::fs::metadata(state.join("instances").join(&instance.id)).and_then(|about| about.created()).unwrap_or(SystemTime::now());
        let (folder, since) = instance.works_in.as_ref().map_or_else(|| (own(), None), |works_in| (PathBuf::from(works_in), Some(began())));
        Some(Place { id: instance.id.clone(), at: At::Here { folder, since } })
    }

    #[cfg(target_family = "wasm")]
    pub fn of(_store: &dyn crate::store::Store, _instance: &super::Instance) -> Option<Place> {
        None
    }

    /// Looks for what is new, and says whether anything was. It waits for files or a network: not on a window's thread.
    pub async fn look(&self) -> bool {
        match &self.at {
            At::Here { .. } => self.look_here(),
            At::There(way) => self.look_there(way).await,
        }
    }

    /// What the other computer has and is not here yet. One that does not come is asked for again at the next look.
    async fn look_there(&self, way: &Way) -> bool {
        let path = format!("/v1/instances/{}/pictures", self.id);
        let listed: Vec<Drawn> = asked(way, &path).await.unwrap_or_default();
        let seen: Option<Seen> = asked(way, &format!("/v1/instances/{}/artifacts", self.id)).await.ok();
        let mut is_new = seen.is_some() && take(&self.id, |held| std::mem::replace(&mut held.seen, seen.clone()) != seen);
        for one in listed.iter().skip(listed.len().saturating_sub(MOST)) {
            // (Its key goes in an address: only one as they are made here.)
            let is_a_key = !one.key.is_empty() && one.key.chars().all(|letter| letter.is_ascii_alphanumeric());
            if !is_a_key || held().get(&self.id).is_some_and(|held| held.made.iter().any(|made| made.key == one.key)) {
                continue;
            }
            let Some(picture) = asked::<Drawn>(way, &format!("{path}/{}", one.key)).await.ok().and_then(|one| whole(one.bytes)) else { continue };
            take(&self.id, |held| held.add(Made { key: one.key.clone(), name: one.name.clone(), at: one.at, picture }));
            is_new = true;
        }
        is_new
    }

    /// The same, in a folder of this computer's.
    pub fn look_here(&self) -> bool {
        let At::Here { folder, since } = &self.at else { return false };
        let mut files = Vec::new();
        gather(folder, *since, 0, &mut 0, &mut files);
        files.sort();
        // (Oldest first, and no more than are kept: a folder may hold hundreds.)
        let files = files.split_off(files.len().saturating_sub(MOST));
        let mut is_new = false;
        for (at, size, path) in files {
            let written = (at, size);
            let is_known = held().get(&self.id).is_some_and(|held| held.looked_at.get(&path) == Some(&written));
            if is_known {
                continue;
            }
            let picture = std::fs::read(&path).ok().and_then(whole);
            // Written to while it was read: the next look finds it as it is then.
            if std::fs::metadata(&path).ok().and_then(|about| Some((about.modified().ok()?, about.len()))) != Some(written) {
                continue;
            }
            let name = path.strip_prefix(folder).unwrap_or(&path).to_string_lossy().into_owned();
            is_new |= take(&self.id, |held| {
                held.looked_at.insert(path, written);
                let Some(picture) = picture else { return false };
                let mut hasher = DefaultHasher::new();
                (&self.id, &name, picture.bytes()).hash(&mut hasher);
                let at = at.duration_since(SystemTime::UNIX_EPOCH).map(|since| since.as_millis() as u64).unwrap_or_default();
                held.add(Made { key: format!("{:016x}", hasher.finish()), name, at, picture })
            });
        }
        is_new
    }
}

impl Held {
    /// Whether it is one that was not there: written again as it was, it is the same.
    fn add(&mut self, one: Made) -> bool {
        if self.made.iter().any(|made| made.key == one.key) {
            return false;
        }
        self.made.push(one);
        self.made.sort_by_key(|made| made.at);
        let too_many = self.made.len().saturating_sub(MOST);
        self.made.drain(..too_many);
        true
    }
}

/// Change what is held of a run.
fn take<T>(id: &str, how: impl FnOnce(&mut Held) -> T) -> T {
    let mut all = held();
    if all.len() >= MOST_RUNS && !all.contains_key(id) {
        all.pop_first();
    }
    how(all.entry(id.to_string()).or_default())
}

/// What the other computer has at `path`, or why it did not come.
#[cfg(target_family = "wasm")]
pub async fn asked<T: serde::de::DeserializeOwned>(way: &Way, path: &str) -> Result<T, Problem> {
    let lost = |why: String| Problem::new(dry_core::remote::Code::Unknown, why);
    let reply = crate::web::connect::asked("GET", path, Some(way), None).await.map_err(lost)?;
    if reply.status != 200 {
        return Err(dry_core::remote::problem_in(&reply));
    }
    serde_json::from_str(&reply.body).map_err(|problem| lost(format!("The computer sent something else than was asked: {problem}")))
}

#[cfg(not(target_family = "wasm"))]
pub async fn asked<T: serde::de::DeserializeOwned>(way: &Way, path: &str) -> Result<T, Problem> {
    way.read(path)
}

/// Has the other computer do what `path` is for, or says why it did not.
#[cfg(target_family = "wasm")]
pub async fn told(way: &Way, path: &str, body: &serde_json::Value) -> Result<(), String> {
    let reply = crate::web::connect::asked("POST", path, Some(way), Some(body)).await?;
    if reply.status == 200 { Ok(()) } else { Err(dry_core::remote::problem_in(&reply).error) }
}

#[cfg(not(target_family = "wasm"))]
pub async fn told(way: &Way, path: &str, body: &serde_json::Value) -> Result<(), String> {
    way.send(path, body)
}

fn gather(folder: &Path, since: Option<SystemTime>, deep: usize, looked: &mut usize, files: &mut Vec<(SystemTime, u64, PathBuf)>) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        *looked += 1;
        if *looked > MOST_FILES {
            return;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        // (The entry's own kind: a link is neither, and is not followed out of the folder.)
        let Ok(kind) = entry.file_type() else { continue };
        if name.starts_with('.') || PASSED_BY.contains(&name.as_str()) {
            continue;
        }
        if kind.is_dir() && deep < DEEPEST {
            gather(&entry.path(), since, deep + 1, looked, files);
        } else if kind.is_file() && is_a_pictures_name(&name) {
            let Ok(about) = entry.metadata() else { continue };
            let Ok(at) = about.modified() else { continue };
            if (1..=MOST_BYTES).contains(&about.len()) && since.is_none_or(|since| at >= since) {
                files.push((at, about.len(), entry.path()));
            }
        }
    }
}

fn is_a_pictures_name(name: &str) -> bool {
    let ending = name.rsplit_once('.').map(|(_, ending)| ending.to_lowercase()).unwrap_or_default();
    ["png", "jpg", "jpeg"].contains(&ending.as_str())
}

/// The picture, if it can be read to its end.
fn whole(bytes: Vec<u8>) -> Option<Arc<Image>> {
    // (Its reader fills in what is missing at the end of a JPEG with grey: the mark of its end says it.)
    let is_cut_off = bytes.starts_with(&[0xFF, 0xD8]) && !bytes[bytes.len().saturating_sub(64)..].windows(2).any(|end| end == [0xFF, 0xD9]);
    if is_cut_off || image::load_from_memory(&bytes).is_err() {
        return None;
    }
    crate::pictures::read(bytes).ok()
}

/// Those of a run that are held and may be sent, oldest first, without their bytes.
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub fn drawn(id: &str) -> Vec<Drawn> {
    let all = held();
    let sent = all.get(id).into_iter().flat_map(|held| &held.made).filter(|made| made.picture.bytes().len() <= MOST_SENT);
    sent.map(|made| Drawn { key: made.key.clone(), name: made.name.clone(), at: made.at, bytes: Vec::new() }).collect()
}

/// One of them, whole.
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub fn drawn_one(id: &str, key: &str) -> Option<Drawn> {
    let all = held();
    let made = all.get(id)?.made.iter().find(|made| made.key == key)?;
    Some(Drawn { key: made.key.clone(), name: made.name.clone(), at: made.at, bytes: made.picture.bytes().to_vec() })
}

/// What another computer's run keeps in front of itself, as far as it was asked for.
pub fn seen_there(id: &str) -> Option<Seen> {
    held().get(id)?.seen.clone()
}

/// The one a source names, while it is held.
pub fn named(source: &str) -> Option<Arc<Image>> {
    let key = source.strip_prefix(SOURCE)?;
    held().values().flat_map(|held| &held.made).find(|made| made.key == key).map(|made| made.picture.clone())
}

/// The newest, as the page shows it large; then those before it, newest first.
pub fn records(id: &str, language: &Language) -> (Vec<Record>, Vec<Record>) {
    let all = held();
    let made = all.get(id).map(|held| &held.made[..]).unwrap_or_default();
    let record = |one: &Made| {
        let time = chrono::Local.timestamp_millis_opt(one.at as i64).single().map(|at| at.format("%H:%M:%S").to_string()).unwrap_or_default();
        let about = language.fill(word::LIVE_PICTURE_AT, &[("name", &one.name), ("time", &time)]);
        let values = [("source", format!("{SOURCE}{}", one.key)), ("about", about), ("time", time)];
        Record { id: one.key.clone(), values: values.map(|(name, words)| (name.to_string(), words)).to_vec() }
    };
    let mut records = made.iter().rev().map(record);
    (records.next().into_iter().collect(), records.collect())
}

/// What `records` gives, as `--check` and the tests show it.
#[cfg(not(target_family = "wasm"))]
pub fn sample() -> (Vec<Record>, Vec<Record>) {
    let one = |id: &str, source: &str| {
        let values = [("source", source), ("about", "look-2.png, at 10:04:05"), ("time", "10:04:05")];
        Record { id: id.to_string(), values: values.map(|(name, words)| (name.to_string(), words.to_string())).to_vec() }
    };
    (vec![one("b", "pebbles-light")], vec![one("a", "pebbles-light")])
}

/// Lets go of what is held of a run.
#[cfg(test)]
fn forget(id: &str) {
    held().remove(id);
}

#[cfg(all(test, unix, not(target_family = "wasm")))]
mod tests {
    use super::*;
    use dry_core::ui::LANGUAGES;
    use image::{ImageFormat, RgbImage};
    use std::time::Duration;

    struct Scratch(PathBuf);

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn scratch(test: &str) -> (Scratch, Place) {
        let folder = std::env::temp_dir().join(format!("dry-pictures-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        (Scratch(folder.clone()), Place { id: test.to_string(), at: At::Here { folder, since: None } })
    }

    /// A picture of one colour with some noise in it, so that its file is as long as a real one's.
    fn picture(red: u8, format: ImageFormat) -> Vec<u8> {
        let mut bytes = std::io::Cursor::new(Vec::new());
        RgbImage::from_fn(64, 48, |x, y| image::Rgb([red, (x * y) as u8, (x ^ y) as u8])).write_to(&mut bytes, format).unwrap();
        bytes.into_inner()
    }

    fn folder_of(place: &Place) -> &Path {
        match &place.at {
            At::Here { folder, .. } => folder,
            At::There(_) => unreachable!(),
        }
    }

    /// Written `at` so many seconds.
    fn write(place: &Place, name: &str, bytes: &[u8], at: u64) {
        let path = folder_of(place).join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, bytes).unwrap();
        std::fs::File::open(path).unwrap().set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000 + at)).unwrap();
    }

    fn shown(place: &Place) -> Vec<String> {
        let (newest, earlier) = records(&place.id, &LANGUAGES[0]);
        assert!(newest.len() < 2 && (earlier.is_empty() || newest.len() == 1));
        newest.iter().chain(&earlier).map(|one| {
            assert!(named(&one.words("source")).is_some(), "{one:?}");
            one.words("about").split(',').next().unwrap().to_string()
        }).collect()
    }

    #[cfg(not(target_os = "ios"))] // (A phone has none of it.)
    #[test]
    fn each_is_shown_by_itself_the_newest_first_and_one_written_over_stays_among_the_earlier() {
        let (_scratch, place) = scratch("order");
        assert!(!place.look_here() && shown(&place).is_empty());
        write(&place, "look-1.png", &picture(10, ImageFormat::Png), 1);
        assert!(place.look_here());
        write(&place, "out/look-2.jpg", &picture(20, ImageFormat::Jpeg), 2);
        write(&place, "notes.txt", b"no picture", 3);
        write(&place, ".hidden/a.png", &picture(30, ImageFormat::Png), 3);
        write(&place, "node_modules/a.png", &picture(30, ImageFormat::Png), 3);
        assert!(place.look_here() && !place.look_here(), "once each");
        assert_eq!(shown(&place), ["out/look-2.jpg", "look-1.png"]);
        write(&place, "look-1.png", &picture(40, ImageFormat::Png), 4);
        assert!(place.look_here());
        assert_eq!(shown(&place), ["look-1.png", "out/look-2.jpg", "look-1.png"]);
        // Another computer is told the same, oldest first, and gets each whole.
        let sent = drawn(&place.id);
        assert_eq!(sent.iter().map(|one| one.name.as_str()).collect::<Vec<_>>(), ["look-1.png", "out/look-2.jpg", "look-1.png"]);
        assert!(sent.iter().all(|one| one.bytes.is_empty()));
        assert_eq!(drawn_one(&place.id, &sent[2].key).unwrap().bytes, picture(40, ImageFormat::Png));
        assert!(drawn_one("another", &sent[2].key).is_none());
        // Written again as it was, it is no other picture.
        write(&place, "look-1.png", &picture(40, ImageFormat::Png), 5);
        assert!(!place.look_here());
        forget(&place.id);
        assert!(shown(&place).is_empty());
    }

    #[test]
    fn one_half_written_is_shown_once_it_is_whole_and_never_before() {
        let (_scratch, place) = scratch("half");
        for (name, format, at) in [("a.png", ImageFormat::Png, 10), ("b.jpg", ImageFormat::Jpeg, 20)] {
            let bytes = picture(50, format);
            for part in 1..10 {
                write(&place, name, &bytes[..bytes.len() * part / 10], at + part as u64);
                assert!(!place.look_here(), "{name}, {part} tenths of it");
            }
            write(&place, name, &bytes, at + 10);
            assert!(place.look_here(), "{name}");
        }
        assert_eq!(shown(&place), ["b.jpg", "a.png"]);
        forget(&place.id);
    }

    #[test]
    fn the_newest_few_are_kept_and_nothing_is_followed_out_of_the_folder() {
        let (_scratch, mut place) = scratch("many");
        for number in 0..MOST as u64 + 5 {
            write(&place, &format!("{number}.png"), &picture(number as u8, ImageFormat::Png), number);
            place.look_here();
        }
        let all = shown(&place);
        assert_eq!((all.len(), all[0].as_str(), all[MOST - 1].as_str()), (MOST, "16.png", "5.png"));
        forget(&place.id);
        let (_other, elsewhere) = scratch("elsewhere");
        write(&elsewhere, "theirs.png", &picture(1, ImageFormat::Png), 99);
        std::os::unix::fs::symlink(folder_of(&elsewhere), folder_of(&place).join("link")).unwrap();
        std::os::unix::fs::symlink(folder_of(&elsewhere).join("theirs.png"), folder_of(&place).join("link.png")).unwrap();
        place.look_here();
        assert!(!shown(&place).iter().any(|name| name.contains("link")));
        forget(&place.id);
        // Of a folder of the person's: only what came since the run began.
        place.at = At::Here { folder: folder_of(&place).to_path_buf(), since: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_015)) };
        place.look_here();
        assert_eq!(shown(&place), ["16.png", "15.png"]);
        forget(&place.id);
    }
}
