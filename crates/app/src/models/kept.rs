//! A model's files, once they are here: `models/kept/{sha256}` in the state's folder, not in the store,
//! whose documents are small. A file is named by its hash, so two models share one, and a file that is
//! there under its name was checked when it came. One that is still coming is `{sha256}.part`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use dry_core::models::{File, Model};
use dry_core::voice::Part;

use super::run;

fn folder(state: &Path) -> PathBuf {
    state.join("models").join("kept")
}

/// Where a file is, or will be.
pub fn place(state: &Path, file: &File) -> PathBuf {
    folder(state).join(&file.sha256)
}

pub fn part(state: &Path, file: &File) -> PathBuf {
    folder(state).join(format!("{}.part", file.sha256))
}

/// Whether a file is here, whole.
pub fn is_kept(state: &Path, file: &File) -> bool {
    fs::metadata(place(state, file)).is_ok_and(|found| found.is_file() && found.len() == file.size)
}

/// How many of a model's bytes are here, those of a file that was cut off too.
pub fn have(state: &Path, model: &Model) -> u64 {
    let of = |file: &File| if is_kept(state, file) { file.size } else { fs::metadata(part(state, file)).map_or(0, |found| found.len().min(file.size - 1)) };
    distinct(model).into_iter().map(of).sum()
}

/// Its files, each once.
pub fn distinct(model: &Model) -> Vec<&File> {
    let mut files: Vec<&File> = Vec::new();
    for file in &model.files {
        if !files.iter().any(|other| other.sha256 == file.sha256) {
            files.push(file);
        }
    }
    files
}

/// What a model is made of, for what reads it into memory. (Only when all of it is here.)
pub fn parts(state: &Path, model: &Model) -> Vec<Part> {
    model.files.iter().map(|file| Part { part: file.part.clone(), name: file.name.clone(), language: file.language.clone(), path: place(state, file) }).collect()
}

/// Take a model's files away, but for those that another whole model needs. Says how many bytes that freed.
pub fn remove(state: &Path, model: &Model, all: &[Model]) -> Result<u64, String> {
    if fetching(state, &model.id).is_some() {
        return Err(format!("{}: it is being fetched; stop that first", model.id));
    }
    run::let_go(state, &model.id)?;
    let others = all.iter().filter(|other| other.id != model.id && !other.files.is_empty() && other.files.iter().all(|file| is_kept(state, file)));
    let needed: Vec<&str> = others.flat_map(|other| &other.files).map(|file| file.sha256.as_str()).collect();
    let mut freed = 0;
    for file in distinct(model).into_iter().filter(|file| !needed.contains(&file.sha256.as_str())) {
        for path in [place(state, file), part(state, file)] {
            let Ok(found) = fs::metadata(&path) else { continue };
            fs::remove_file(&path).map_err(|why| format!("{}: {why}", path.display()))?;
            freed += found.len();
        }
    }
    Ok(freed)
}

// ── What is being fetched ────────────────────────────────────────────────

/// How far each is, by the state's folder and the model; and whether the person stopped it.
static COMING: Mutex<BTreeMap<(PathBuf, String), (u64, bool)>> = Mutex::new(BTreeMap::new());

fn coming() -> MutexGuard<'static, BTreeMap<(PathBuf, String), (u64, bool)>> {
    COMING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// How many bytes are here of one that is being fetched; none: it is not.
pub fn fetching(state: &Path, id: &str) -> Option<u64> {
    coming().get(&(state.to_path_buf(), id.to_string())).map(|(have, _)| *have)
}

/// Stop fetching: what came is kept for the next time. False: it was not being fetched.
pub fn stop_fetching(state: &Path, id: &str) -> bool {
    coming().get_mut(&(state.to_path_buf(), id.to_string())).map(|of| of.1 = true).is_some()
}

// (Only where something is fetched.)
/// One fetch, from its beginning until it is dropped, whatever came of it.
#[cfg_attr(any(target_family = "wasm", target_os = "ios"), allow(dead_code))]
pub struct Coming((PathBuf, String));

#[cfg_attr(any(target_family = "wasm", target_os = "ios"), allow(dead_code))]
impl Coming {
    /// None: another fetches it already.
    pub fn begin(state: &Path, id: &str) -> Option<Coming> {
        let key = (state.to_path_buf(), id.to_string());
        let mut coming = coming();
        if coming.contains_key(&key) {
            return None;
        }
        coming.insert(key.clone(), (0, false));
        Some(Coming(key))
    }

    /// So many bytes are here. False: the person stopped it.
    pub fn is(&self, have: u64) -> bool {
        coming().get_mut(&self.0).is_some_and(|of| {
            of.0 = have;
            !of.1
        })
    }
}

impl Drop for Coming {
    fn drop(&mut self) {
        coming().remove(&self.0);
    }
}
