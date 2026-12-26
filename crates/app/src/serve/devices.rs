//! KeptDevices: the devices allowed into this app's server, kept in the
//! app's store as one document, so they are still allowed after a restart.
//!
//! ```text
//!   server/devices.json   [ { "id": "d1", "name": "Sam's laptop",
//!                             "hash": "<SHA-256 of its token>", "paired": 1765800000, "seen": 1765800000 },
//!                           { "id": "d2", "name": "Sam's phone", "hash": "…", "paired": 1765800100, "seen": 1765800100,
//!                             "remote": true, "grant": "watch" } ]
//!   server/seen.json      { "d1": 1765830000 }
//! ```
//!
//! `remote` and `grant` are kept only of the one device that is this
//! machine's remote control (the phone that scanned the QR picture): it is
//! asked of its grant, `watch` or `control`, and of none of the switches
//! (the server's `grants.rs`). A new one takes the old one's place in one
//! write of the document (`replace_remote`), so there are never two. The
//! grant is changed here, by the tool `grant_device` (`grant_in`), and
//! nowhere else: the server has no route for it. Every lookup reads the
//! document again, so a changed grant counts at the device's next request.
//!
//! When each device was last seen is kept apart, in `seen.json`: a device
//! opens its stream of changes about once a minute, and if that wrote
//! `devices.json`, a device removed on the page at the same moment could be
//! written back by it. Only pairing and removing write `devices.json`.
//!
//! Only each token's hash is kept, never the token: the server hashes the
//! token a request carries and looks that up. Every lookup reads the
//! document again, so a device removed on the page is cut off at its next
//! request.
//!
//! The server's thread calls these, so each call opens its own store from
//! the shelf. A device paired or removed wakes the host, which tells the
//! window, and it shows the list again.
//!
//! Two writers of `devices.json` at the same moment (a device pairing while
//! another is removed on the page) could lose one of the two changes: both
//! are done by hand, seconds apart, so this is said here and not locked
//! against. The same holds for a grant changed on the page in the very
//! moment a new phone takes the remote control's place: the page's write
//! could put the replaced phone back. Whoever does both is the person, at
//! this machine; the list on the page shows what was kept.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::mpsc::Sender;

use dry_core::remote::Grant;
use dry_server::{Device, Devices};

use crate::network::DeviceLine;
use crate::report;
use crate::store::Store;
use crate::store::shelf::Shelf;

/// Where the devices are kept.
pub const DEVICES: &str = "server/devices.json";

/// When each device was last seen, by its id.
const SEEN: &str = "server/seen.json";

/// The highest device number ever added, so a forgotten device's id is
/// never given again (as `instance-versions.txt` does for instances).
const HIGHEST: &str = "server/highest-device.txt";

/// The devices allowed in, kept in the store the shelf opens.
pub struct KeptDevices {
    shelf: Arc<dyn Shelf>,
    /// Told when the list changes, so the window shows it again.
    wake: Sender<()>,
}

impl KeptDevices {
    pub fn new(shelf: Arc<dyn Shelf>, wake: Sender<()>) -> KeptDevices {
        KeptDevices { shelf, wake }
    }

    /// The devices as kept; none when the store or the document cannot be
    /// read, which refuses every device, so it is said.
    fn read(&self) -> Vec<Device> {
        let devices = self.shelf.open().and_then(|store| read(store.as_ref()));
        devices.unwrap_or_else(|problem| {
            report(&format!("no device is let in: {problem}"));
            Vec::new()
        })
    }

    /// Change the list, keep it, and wake the window.
    // (`impl FnOnce(&mut Vec<Device>) -> …`: a small function passed in, as a
    // Java lambda, given the list to change, called once.)
    fn change(&self, how: impl FnOnce(&mut Vec<Device>) -> Result<(), String>) -> Result<(), String> {
        let store = self.shelf.open()?;
        let mut devices = read(store.as_ref())?;
        how(&mut devices)?;
        keep(store.as_ref(), &devices)?;
        // A send fails only when the window stopped listening: nothing to tell.
        let _ = self.wake.send(());
        Ok(())
    }
}

impl Devices for KeptDevices {
    fn list(&self) -> Vec<Device> {
        self.read()
    }

    fn find(&self, hash: &str) -> Option<Device> {
        self.read().into_iter().find(|device| device.hash == hash)
    }

    fn add(&self, device: Device) -> Result<(), String> {
        let number = dry_server::number_of(&device.id);
        self.change(|devices| {
            devices.push(device);
            Ok(())
        })?;
        let store = self.shelf.open()?;
        let highest = highest_given(store.as_ref()).max(number);
        store.write_bytes(HIGHEST, highest.to_string().as_bytes())
    }

    fn replace_remote(&self, device: Device) -> Result<(), String> {
        let number = dry_server::number_of(&device.id);
        // One change, kept in one write: the remote control there was is
        // gone from the document the moment the new one is in it.
        self.change(|devices| {
            // (`take`: the list out, leaving an empty one, filled again at once.)
            *devices = dry_server::with_remote_replaced(std::mem::take(devices), device);
            Ok(())
        })?;
        let store = self.shelf.open()?;
        let highest = highest_given(store.as_ref()).max(number);
        store.write_bytes(HIGHEST, highest.to_string().as_bytes())
    }

    fn forget(&self, id: &str) -> Result<(), String> {
        self.change(|devices| forget_one(devices, id))
    }

    fn seen(&self, id: &str, now: u64) {
        let Ok(store) = self.shelf.open() else { return };
        let mut seen = seen_times(store.as_ref());
        seen.insert(id.to_string(), now);
        // Only a time to show: a failure to keep it changes nothing else.
        if let Ok(bytes) = serde_json::to_vec_pretty(&seen) {
            let _ = store.write_bytes(SEEN, &bytes);
        }
    }

    fn highest_given(&self) -> u64 {
        self.shelf.open().map(|store| highest_given(store.as_ref())).unwrap_or(0)
    }
}

/// The highest device number ever added; 0 when none was, or when the
/// file cannot be read (the ids in the list still count, `next_id`).
fn highest_given(store: &dyn Store) -> u64 {
    let Ok(Some(bytes)) = store.read_bytes(HIGHEST) else { return 0 };
    String::from_utf8_lossy(&bytes).trim().parse().unwrap_or(0)
}

/// The devices kept in `store`, each with when it was last seen; none when
/// none are.
pub fn read(store: &dyn Store) -> Result<Vec<Device>, String> {
    let Some(bytes) = store.read_bytes(DEVICES)? else { return Ok(Vec::new()) };
    let mut devices: Vec<Device> = serde_json::from_slice(&bytes).map_err(|e| format!("{DEVICES}: {e}"))?;
    let seen = seen_times(store);
    for device in &mut devices {
        if let Some(&when) = seen.get(&device.id) {
            device.seen = device.seen.max(when);
        }
    }
    Ok(devices)
}

/// When each device was last seen; none known when the document is not
/// there or cannot be read (it is only times to show).
fn seen_times(store: &dyn Store) -> BTreeMap<String, u64> {
    let bytes = store.read_bytes(SEEN).ok().flatten().unwrap_or_default();
    serde_json::from_slice(&bytes).unwrap_or_default()
}

/// Keep the devices in `store`. Where the notices of one that is in it no
/// longer went is forgotten in the same act.
fn keep(store: &dyn Store, devices: &[Device]) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(devices).map_err(|e| e.to_string())?;
    // The hashes are not the tokens, but they are no one else's to read.
    store.write_private(DEVICES, &bytes)?;
    // (The device is out all the same; nothing is sent to one that is not in the list.)
    if let Err(problem) = super::push::keep_only(store, devices) {
        report(&format!("where the notices of a removed device went was not forgotten: {problem}"));
    }
    Ok(())
}

/// Remove the device with this id from the list, or say there is none.
fn forget_one(devices: &mut Vec<Device>, id: &str) -> Result<(), String> {
    let before = devices.len();
    devices.retain(|device| device.id != id);
    if devices.len() == before {
        return Err(format!("{id}: no paired device by that id"));
    }
    Ok(())
}

/// Remove a device from the list kept in `store`: the remove button's tool.
/// The server reads the list at every request, so the device is cut off at
/// once, whether the server runs now or not.
pub fn forget_in(store: &dyn Store, id: &str) -> Result<String, String> {
    let mut devices = read(store)?;
    forget_one(&mut devices, id)?;
    keep(store, &devices)?;
    Ok(format!("{id}: removed; it can no longer reach this server"))
}

/// Give a device in the list kept in `store` another grant: the tool
/// `grant_device`, called at this machine only. The server reads the list
/// at every request and at every wake of a stream, so the grant counts at
/// once, whether the server runs now or not. A device is made neither the
/// remote control nor an ordinary one by it: only what it may do changes.
pub fn grant_in(store: &dyn Store, id: &str, grant: Grant) -> Result<String, String> {
    let mut devices = read(store)?;
    let device = devices.iter_mut().find(|device| device.id == id).ok_or_else(|| format!("{id}: no paired device by that id"))?;
    device.grant = Some(grant);
    let name = device.name.clone();
    keep(store, &devices)?;
    Ok(format!("{id}: {name} is asked of its grant alone from now on: {}", grant.says()))
}

/// The devices as the page lists them.
pub fn lines(store: &dyn Store) -> Vec<DeviceLine> {
    let devices = read(store).unwrap_or_default();
    let line = |device: Device| DeviceLine { id: device.id, name: device.name, paired: device.paired, seen: device.seen, remote: device.remote, grant: device.grant };
    devices.into_iter().map(line).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::shelf::InMemory;
    use std::sync::mpsc::channel;

    fn device(id: &str, hash: &str) -> Device {
        Device { id: id.into(), name: format!("phone {id}"), hash: hash.into(), paired: 10, seen: 10, remote: false, grant: None }
    }

    fn remote(id: &str, hash: &str, grant: Grant) -> Device {
        Device { remote: true, grant: Some(grant), ..device(id, hash) }
    }

    #[test]
    fn a_new_remote_control_takes_the_old_ones_place_in_one_write_and_an_ordinary_device_stays() {
        let shelf = Arc::new(InMemory::new());
        let (wake, woken) = channel();
        let devices = KeptDevices::new(shelf.clone(), wake.clone());
        devices.add(device("d1", "aaa")).unwrap();
        devices.replace_remote(remote("d2", "bbb", Grant::Watch)).unwrap();
        devices.replace_remote(remote("d3", "ccc", Grant::Control)).unwrap();
        assert_eq!(devices.list(), [device("d1", "aaa"), remote("d3", "ccc", Grant::Control)]);
        assert_eq!(devices.find("bbb"), None, "the replaced one's token finds nobody");
        assert_eq!(woken.try_iter().count(), 3, "each change woke the host, which wakes the server's streams");
        // Its id is never given again, after a restart too.
        let restarted = KeptDevices::new(shelf.clone(), wake);
        assert_eq!(dry_server::next_id(&restarted.list(), restarted.highest_given()), "d4");
        // As the document keeps them: an ordinary device as it always was.
        let kept = String::from_utf8(shelf.open().unwrap().read_bytes(DEVICES).unwrap().unwrap()).unwrap();
        let kept: serde_json::Value = serde_json::from_str(&kept).unwrap();
        assert_eq!(kept[0], serde_json::json!({ "id": "d1", "name": "phone d1", "hash": "aaa", "paired": 10, "seen": 10 }));
        assert_eq!(kept[1], serde_json::json!({ "id": "d3", "name": "phone d3", "hash": "ccc", "paired": 10, "seen": 10, "remote": true, "grant": "control" }));
    }

    #[test]
    fn a_list_kept_before_there_were_grants_reads_back_with_no_remote_control_in_it() {
        let shelf = InMemory::new();
        let store = shelf.open().unwrap();
        store.write_bytes(DEVICES, br#"[{"id":"d1","name":"phone d1","hash":"aaa","paired":10,"seen":10}]"#).unwrap();
        assert_eq!(read(store.as_ref()), Ok(vec![device("d1", "aaa")]));
        assert_eq!(lines(store.as_ref()).iter().map(|line| (line.remote, line.grant)).collect::<Vec<_>>(), [(false, None)]);
    }

    #[test]
    fn the_grant_tool_changes_what_one_device_may_do_and_nothing_else_of_it() {
        let shelf = InMemory::new();
        let store = shelf.open().unwrap();
        keep(store.as_ref(), &[device("d1", "aaa"), remote("d2", "bbb", Grant::Control)]).unwrap();
        assert_eq!(grant_in(store.as_ref(), "d2", Grant::Watch), Ok("d2: phone d2 is asked of its grant alone from now on: it may watch, and changes nothing".into()));
        assert_eq!(read(store.as_ref()), Ok(vec![device("d1", "aaa"), remote("d2", "bbb", Grant::Watch)]));
        assert_eq!(grant_in(store.as_ref(), "d9", Grant::Control), Err("d9: no paired device by that id".into()));
        // An ordinary device given a grant stays an ordinary device: no
        // new remote control takes its place.
        grant_in(store.as_ref(), "d1", Grant::Watch).unwrap();
        assert_eq!(read(store.as_ref()).unwrap()[0], Device { grant: Some(Grant::Watch), ..device("d1", "aaa") });
    }

    #[test]
    fn a_paired_device_is_found_by_its_hash_until_it_is_forgotten() {
        let shelf = Arc::new(InMemory::new());
        let (wake, woken) = channel();
        let devices = KeptDevices::new(shelf.clone(), wake);
        assert!(devices.list().is_empty());
        devices.add(device("d1", "aaa")).unwrap();
        devices.add(device("d2", "bbb")).unwrap();
        assert_eq!(devices.find("bbb").map(|found| found.id), Some("d2".into()));
        assert_eq!(devices.find("zzz"), None);
        devices.forget("d2").unwrap();
        assert_eq!(devices.find("bbb"), None);
        assert_eq!(devices.forget("d2"), Err("d2: no paired device by that id".into()));
        assert_eq!(woken.try_iter().count(), 3, "each change woke the window");
    }

    /// A forgotten device's id is never given to the next one, after a
    /// restart too: the highest number is kept beside the list.
    #[test]
    fn a_forgotten_devices_id_is_never_given_again() {
        let shelf = Arc::new(InMemory::new());
        let (wake, _woken) = channel();
        let devices = KeptDevices::new(shelf.clone(), wake.clone());
        devices.add(device("d1", "aaa")).unwrap();
        devices.forget("d1").unwrap();
        let restarted = KeptDevices::new(shelf, wake);
        assert_eq!(dry_server::next_id(&restarted.list(), restarted.highest_given()), "d2");
    }

    #[test]
    fn only_the_hash_is_kept_and_it_reads_back_after_a_restart() {
        let shelf = Arc::new(InMemory::new());
        let (wake, _woken) = channel();
        KeptDevices::new(shelf.clone(), wake.clone()).add(device("d1", "the-hash")).unwrap();
        let kept = String::from_utf8(shelf.open().unwrap().read_bytes(DEVICES).unwrap().unwrap()).unwrap();
        assert!(kept.contains("\"hash\": \"the-hash\"") && !kept.contains("token"), "{kept}");
        // A new KeptDevices, as after a restart, finds what was kept.
        assert_eq!(KeptDevices::new(shelf, wake).list(), [device("d1", "the-hash")]);
    }

    #[test]
    fn seen_notes_the_time_and_a_gone_device_is_passed_by() {
        let shelf = Arc::new(InMemory::new());
        let (wake, _woken) = channel();
        let devices = KeptDevices::new(shelf, wake);
        devices.add(device("d1", "aaa")).unwrap();
        devices.seen("d1", 99);
        devices.seen("d9", 99);
        assert_eq!(devices.list()[0].seen, 99);
    }

    #[test]
    fn the_remove_button_forgets_a_device_in_the_store() {
        let shelf = InMemory::new();
        let store = shelf.open().unwrap();
        keep(store.as_ref(), &[device("d1", "aaa")]).unwrap();
        assert_eq!(forget_in(store.as_ref(), "d1"), Ok("d1: removed; it can no longer reach this server".into()));
        assert!(lines(store.as_ref()).is_empty());
        assert_eq!(forget_in(store.as_ref(), "d1"), Err("d1: no paired device by that id".into()));
    }

    /// Whichever way a device goes, where its notices went is kept no longer than it is.
    #[test]
    fn a_device_that_goes_takes_its_push_address_with_it() {
        let shelf = Arc::new(InMemory::new());
        let (wake, _woken) = channel();
        let devices = KeptDevices::new(shelf.clone(), wake);
        let (key, secret) = ("BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4", "BTBZMqHH6r4Tts7J_aSIgg");
        for device in [device("d1", "aaa"), device("d2", "bbb"), device("d3", "ccc"), remote("d4", "ddd", Grant::Watch)] {
            let to = dry_core::remote::PushTo { endpoint: format!("https://web.push.apple.com/{}", device.id), p256dh: key.into(), auth: secret.into() };
            let id = device.id.clone();
            devices.add(device).unwrap();
            super::super::push::keep(shelf.open().unwrap().as_ref(), &id, Some(to)).unwrap();
        }
        let kept = || String::from_utf8(shelf.open().unwrap().read_bytes("server/push.json").unwrap().unwrap()).unwrap();
        let there = || ["d1", "d2", "d3", "d4"].into_iter().filter(|id| kept().contains(&format!("apple.com/{id}"))).collect::<Vec<_>>();
        assert_eq!(there(), ["d1", "d2", "d3", "d4"]);
        forget_in(shelf.open().unwrap().as_ref(), "d1").unwrap();
        assert_eq!(there(), ["d2", "d3", "d4"], "removed on the page");
        devices.forget("d2").unwrap();
        assert_eq!(there(), ["d3", "d4"], "it unpaired itself");
        devices.replace_remote(remote("d5", "eee", Grant::Watch)).unwrap();
        assert_eq!(there(), ["d3"], "another is the remote control now");
    }

    #[test]
    fn a_device_removed_while_its_stream_opens_stays_removed() {
        // The real state folder, as the window and the server's thread
        // each open it: the stream's "seen" never writes the list back.
        let folder = std::env::temp_dir().join(format!("dry-devices-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let shelf = Arc::new(crate::store::shelf::StateFolder { folder: folder.clone() });
        let (wake, _woken) = channel();
        let devices = KeptDevices::new(shelf.clone(), wake);
        devices.add(device("d1", "aaa")).unwrap();
        std::thread::scope(|scope| {
            scope.spawn(|| (0..200).for_each(|time| devices.seen("d1", time)));
            scope.spawn(|| forget_in(shelf.open().unwrap().as_ref(), "d1").unwrap());
        });
        assert_eq!(devices.find("aaa"), None);
        let _ = std::fs::remove_dir_all(&folder);
    }
}
