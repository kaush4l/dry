//! A model's files, fetched after the person's yes and never before it.
//!
//! ```text
//!   for each file:  is there room? ──► GET, from where it was cut ──► written, hashed on the way ──► the right
//!                                        ▲            │ cut                                          size and
//!                                        └── goes on ─┘ (while more comes each time)                 SHA-256?
//!                                                                         no: thrown away, once more ◄──┤
//!                                                                         named by its hash, kept ◄─────┘
//! ```
//!
//! | what happens | what is done |
//! |---|---|
//! | the line is cut | it goes on from the last byte (`Range`); when nothing more came, it stops, and the next yes goes on |
//! | the server sends the whole file when asked for a part of it | from the start |
//! | the hash or the size is another | thrown away and fetched once more; then it stops and names the file |
//! | it sends the request elsewhere (`https://` only) | followed, five times at most: the hash says whether it is the right file |
//!
//! TLS is the strict one this app uses everywhere (`serve/web_fetch.rs`). No key and no name is sent.

use std::fs::{self, File as OnDisk, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;

use dry_core::models::{File, Model};
use ring::digest::{Context, SHA256};

use super::kept::{self, Coming};
use super::megabytes;
use crate::host;
use crate::serve::web_fetch::agent;

/// How often a request may be sent elsewhere.
const MOST_REDIRECTS: usize = 5;
/// What is left free on the disk, whatever is fetched.
const LEFT_FREE: u64 = 500_000_000;

/// Fetch what a model lacks, and wait until it is here. Says how it went; what came before it was cut or
/// stopped stays, and the next time goes on from there.
pub fn fetch(state: &Path, model: &Model) -> Result<String, String> {
    let Some(coming) = Coming::begin(state, &model.id) else { return Err(format!("{}: it is being fetched already", model.id)) };
    let missing: Vec<&File> = kept::distinct(model).into_iter().filter(|file| !kept::is_kept(state, file)).collect();
    let (bytes, have) = (model.bytes(), kept::have(state, model));
    fs::create_dir_all(kept::place(state, model.files.first().ok_or("it has no files")?).with_file_name("")).map_err(|why| format!("{}: {why}", state.display()))?;
    if let Some(free) = host::free_room(state)
        && free < (bytes - have) + LEFT_FREE
    {
        return Err(format!("{}: {} more are needed, and {} of the disk are free. Nothing was fetched.", model.name, megabytes(bytes - have), megabytes(free)));
    }
    // What is whole already; what is half here is counted by each file as it goes on.
    let mut done: u64 = kept::distinct(model).iter().filter(|file| kept::is_kept(state, file)).map(|file| file.size).sum();
    for file in missing {
        one(state, file, &|here| coming.is(done + here)).map_err(|problem| format!("{}: {problem}", model.name))?;
        done += file.size;
    }
    Ok(format!("{} is here, whole and checked: {}", model.name, megabytes(bytes)))
}

/// Why a file did not come whole.
enum Cut {
    /// The person stopped it, or it cannot be had: said as it is.
    Ends(String),
    /// The line; it may go on.
    Line(String),
    /// These are not the bytes that were promised.
    Wrong(String),
}

/// One file. `goes_on` is told how much of it is here, and says whether to go on.
fn one(state: &Path, file: &File, goes_on: &dyn Fn(u64) -> bool) -> Result<(), String> {
    let part = kept::part(state, file);
    let is_here = || fs::metadata(&part).map_or(0, |found| found.len());
    let mut wrong = 0;
    loop {
        let before = is_here();
        match some(&part, file, goes_on) {
            Ok(()) => return fs::rename(&part, kept::place(state, file)).map_err(|why| format!("{}: {why}", part.display())),
            Err(Cut::Ends(why)) => return Err(why),
            Err(Cut::Line(_)) if is_here() > before => {}
            Err(Cut::Line(why)) => return Err(format!("{why} What came until then is kept: fetch again to go on.")),
            Err(Cut::Wrong(why)) => {
                let _ = fs::remove_file(&part);
                wrong += 1;
                if wrong > 1 {
                    return Err(format!("{}: {why}, twice. It was thrown away.", file.address));
                }
            }
        }
    }
}

/// Go on with a file from where it is, until it is whole and right.
fn some(part: &Path, file: &File, goes_on: &dyn Fn(u64) -> bool) -> Result<(), Cut> {
    let broken = |why: std::io::Error| Cut::Ends(format!("{}: {why}", part.display()));
    let mut hash = Context::new(&SHA256);
    let mut here = read(part, &mut hash).map_err(broken)?;
    if here > file.size {
        fs::remove_file(part).map_err(broken)?;
        return some(part, file, goes_on);
    }
    if here < file.size {
        let (answer, is_part) = ask(&file.address, here)?;
        let mut disk = OpenOptions::new().create(true).append(true).open(part).map_err(broken)?;
        if !is_part && here > 0 {
            // It sends the whole file: from the start.
            disk.set_len(0).map_err(broken)?;
            (hash, here) = (Context::new(&SHA256), 0);
        }
        let mut comes = answer.into_body().into_reader();
        let mut some = vec![0; 256 * 1024];
        loop {
            if !goes_on(here) {
                return Err(Cut::Ends("stopped. What came until then is kept: fetch again to go on.".into()));
            }
            let many = comes.read(&mut some).map_err(|why| Cut::Line(format!("{}: its bytes stopped coming: {why}.", file.address)))?;
            if many == 0 {
                break;
            }
            here += many as u64;
            if here > file.size {
                return Err(Cut::Wrong("it is larger than it should be".into()));
            }
            hash.update(&some[..many]);
            disk.write_all(&some[..many]).map_err(broken)?;
        }
        disk.sync_all().map_err(broken)?;
    }
    if here < file.size {
        return Err(Cut::Line(format!("{}: it ended after {here} of {} bytes.", file.address, file.size)));
    }
    let found: String = hash.finish().as_ref().iter().map(|byte| format!("{byte:02x}")).collect();
    if found == file.sha256 { Ok(()) } else { Err(Cut::Wrong("its SHA-256 is another than it should be".into())) }
}

/// What is there of a file, hashed; how long it is.
fn read(part: &Path, hash: &mut Context) -> std::io::Result<u64> {
    let mut disk = match OnDisk::open(part) {
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        opened => opened?,
    };
    let (mut here, mut some) = (0, vec![0; 1024 * 1024]);
    loop {
        match disk.read(&mut some)? {
            0 => return Ok(here),
            many => {
                hash.update(&some[..many]);
                here += many as u64;
            }
        }
    }
}

/// Ask for a file from the byte `from` on. True: only that part comes.
fn ask(address: &str, from: u64) -> Result<(ureq::http::Response<ureq::Body>, bool), Cut> {
    let mut address = address.to_string();
    for _ in 0..=MOST_REDIRECTS {
        let is_plain = address.starts_with("http://");
        if is_plain && !super::is_here(&address) {
            return Err(Cut::Ends(format!("{address}: plain http:// is taken only from this machine itself")));
        }
        let asked = agent(is_plain).get(&address);
        let asked = if from > 0 { asked.header("Range", format!("bytes={from}-")) } else { asked };
        let answer = asked.call().map_err(|why| Cut::Line(format!("{address} could not be reached: {why}.")))?;
        let header = |name: &str| answer.headers().get(name).and_then(|value| value.to_str().ok()).unwrap_or_default();
        match answer.status().as_u16() {
            200 => return Ok((answer, false)),
            206 if header("content-range").starts_with(&format!("bytes {from}-")) => return Ok((answer, true)),
            206 | 416 => return Err(Cut::Wrong("another part of it came than was asked for".into())),
            301 | 302 | 303 | 307 | 308 => address = elsewhere(&address, header("location")).map_err(Cut::Ends)?,
            status @ 500.. => return Err(Cut::Line(format!("{address} answered {status}."))),
            status => return Err(Cut::Ends(format!("{address} answered {status}."))),
        }
    }
    Err(Cut::Ends(format!("{address}: it was sent elsewhere more than {MOST_REDIRECTS} times")))
}

/// Where a request is sent on to: another path of the same place, or another place over `https://`. From an
/// address over `https://` never to a plain one.
fn elsewhere(address: &str, to: &str) -> Result<String, String> {
    let (scheme, rest) = address.split_once("://").unwrap_or_default();
    if to.starts_with('/') && !to.starts_with("//") {
        return Ok(format!("{scheme}://{}{to}", rest.split('/').next().unwrap_or_default()));
    }
    let is_as_safe = to.starts_with("https://") || scheme == "http" && to.starts_with("http://");
    if is_as_safe { Ok(to.to_string()) } else { Err(format!("{address}: it sends elsewhere ({to:?}), which is not followed")) }
}

#[cfg(test)]
#[path = "fetch_tests.rs"]
mod tests;
