//! Devices: the list of devices allowed in. A device is added when it
//! pairs, and removed on the Mac; a removed device is cut off at once,
//! because every request and every open stream looks it up again.
//!
//! | field    | what it is                                          |
//! |----------|-----------------------------------------------------|
//! | `id`     | `d3`: what the Mac's list and `forget` name it by   |
//! | `name`   | what the device called itself, such as `Sam's phone` |
//! | `hash`   | the SHA-256 of its token; the token itself is never kept |
//! | `paired` | when it paired, in seconds since 1970               |
//! | `seen`   | when it last opened the stream of changes           |
//! | `remote` | it is the one remote control: paired by the QR picture the person chose "Watch only" or "Remote control" for |
//! | `grant`  | what it may do, `watch` or `control`, when it was given a grant; one without is asked of the person's switches (`grants.rs`) |
//!
//! There is one remote control at a time:
//!
//! ```text
//!   devices: d1 (ordinary)  d2 (remote, watch)
//!   a phone trades a code opened as a remote ──► replace_remote(d3)
//!   devices: d1 (ordinary)  d3 (remote, control)     d2 is gone: its token is refused, its streams end
//! ```
//!
//! A device paired the ordinary way is never replaced by that, and the
//! two fields are left out of what is kept for it: a list kept before
//! there were grants reads back as it was.
//!
//! (Java: `Devices` is an interface. `MemoryDevices` here is the class the
//! tests and the example use; the app's class keeps the list in its store.)

use dry_core::remote::Grant;
use serde::{Deserialize, Serialize};
use std::ops::Not;
use std::sync::{Mutex, MutexGuard};

/// The most characters of a device's name that are kept.
pub const MOST_NAME: usize = 60;

/// One device allowed in.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub hash: String,
    pub paired: u64,
    pub seen: u64,
    /// It is the server's one remote control.
    // (`default`: a device kept before this field reads as false;
    // `skip_serializing_if`: left out when false, so such a device is
    // kept as it was.)
    #[serde(default, skip_serializing_if = "Not::not")]
    pub remote: bool,
    /// What it may do, when the person gave it a grant on the server's own
    /// machine. `None`: it is asked of the person's switches.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grant: Option<Grant>,
}

/// The devices allowed in. Every method answers at once.
// (`Send + Sync`: one list is shared by every request, on any thread.)
pub trait Devices: Send + Sync {
    /// Every device, in the order they paired.
    fn list(&self) -> Vec<Device>;
    /// The device whose token has this hash, if it is still allowed in.
    fn find(&self, hash: &str) -> Option<Device>;
    /// Allow one more device in.
    fn add(&self, device: Device) -> Result<(), String>;
    /// Allow this device in as the one remote control: every device that
    /// was the remote control is cut off, and this one added, in one
    /// change, so there are never two. Devices paired the ordinary way stay.
    fn replace_remote(&self, device: Device) -> Result<(), String>;
    /// Cut a device off: its next request is refused, and its open stream ends.
    fn forget(&self, id: &str) -> Result<(), String>;
    /// Note when a device last opened the stream of changes. A device that
    /// is gone is ignored.
    fn seen(&self, id: &str, now: u64);
    /// The highest device number ever added (`d7` is 7), kept after that
    /// device is forgotten, so its id is never given to another device.
    fn highest_given(&self) -> u64;
}

/// The id for the next device: one more than the highest number ever
/// given, or of a device in the list, whichever is higher. An id is never
/// given twice, so a forgotten device's answers are never put to another.
pub fn next_id(devices: &[Device], highest_given: u64) -> String {
    let mut highest = highest_given;
    for device in devices {
        highest = highest.max(number_of(&device.id));
    }
    format!("d{}", highest.saturating_add(1))
}

/// The list after a device takes the remote control's place: without
/// every device that held it, and with `device` at its end. One function,
/// so a list in memory and a list in a file change the same way.
pub fn with_remote_replaced(devices: Vec<Device>, device: Device) -> Vec<Device> {
    let mut kept: Vec<Device> = devices.into_iter().filter(|known| !known.remote).collect();
    kept.push(device);
    kept
}

/// The number in a device's id: `d7` is 7; one not of that form is 0.
pub fn number_of(id: &str) -> u64 {
    match id.strip_prefix('d') {
        Some(digits) => digits.parse::<u64>().unwrap_or(0),
        None => 0,
    }
}

/// A device's name as it is kept: without control characters or invisible
/// ones, trimmed, at most `MOST_NAME` characters, and `A device` when
/// nothing is left. The server's list of devices is how the person checks
/// who paired, so a name must show as what it is.
pub fn clean_name(given: &str) -> String {
    let kept: String = given.chars().filter(|letter| !letter.is_control() && !is_invisible(*letter)).take(MOST_NAME).collect();
    let kept = kept.trim();
    if kept.is_empty() {
        return "A device".to_string();
    }
    kept.to_string()
}

/// Characters that change how the text around them is shown without
/// showing themselves: direction marks, which can make a name read
/// backwards, and joiners and spaces of no width.
fn is_invisible(letter: char) -> bool {
    matches!(letter, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{FEFF}')
}

/// A list of devices kept in memory: gone when the program ends.
#[derive(Debug, Default)]
pub struct MemoryDevices {
    // (`Mutex`: the methods only borrow `&self`, and requests on several
    // threads share the list, so it is changed through a lock.)
    devices: Mutex<Vec<Device>>,
    /// The highest device number ever added.
    highest: Mutex<u64>,
}

impl MemoryDevices {
    pub fn new() -> MemoryDevices {
        MemoryDevices::default()
    }

    /// The list, through its lock.
    fn devices(&self) -> MutexGuard<'_, Vec<Device>> {
        // (A lock is "poisoned" when a thread stopped while holding it. No
        // method here leaves the list half changed, so it is used as it is.)
        self.devices.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Give a device another grant, or none: what the app's tool does to
    /// the list it keeps, on the server's own machine. No route does this.
    pub fn grant(&self, id: &str, grant: Option<Grant>) -> Result<(), String> {
        let mut devices = self.devices();
        let device = devices.iter_mut().find(|device| device.id == id).ok_or_else(|| format!("No paired device has the id {id}."))?;
        device.grant = grant;
        Ok(())
    }
}

impl Devices for MemoryDevices {
    fn list(&self) -> Vec<Device> {
        self.devices().clone()
    }

    fn find(&self, hash: &str) -> Option<Device> {
        self.devices().iter().find(|device| device.hash == hash).cloned()
    }

    fn add(&self, device: Device) -> Result<(), String> {
        let mut devices = self.devices();
        if devices.iter().any(|known| known.id == device.id) {
            return Err(format!("A device with the id {} is already paired.", device.id));
        }
        let mut highest = self.highest.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        *highest = (*highest).max(number_of(&device.id));
        devices.push(device);
        Ok(())
    }

    fn replace_remote(&self, device: Device) -> Result<(), String> {
        let mut devices = self.devices();
        if devices.iter().any(|known| known.id == device.id) {
            return Err(format!("A device with the id {} is already paired.", device.id));
        }
        let mut highest = self.highest.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        *highest = (*highest).max(number_of(&device.id));
        // (`take`: the list out of the lock, leaving an empty one, which
        // the next line fills again.)
        *devices = with_remote_replaced(std::mem::take(&mut *devices), device);
        Ok(())
    }

    fn forget(&self, id: &str) -> Result<(), String> {
        let mut devices = self.devices();
        let before = devices.len();
        devices.retain(|device| device.id != id);
        if devices.len() == before {
            return Err(format!("No paired device has the id {id}."));
        }
        Ok(())
    }

    fn seen(&self, id: &str, now: u64) {
        if let Some(device) = self.devices().iter_mut().find(|device| device.id == id) {
            device.seen = now;
        }
    }

    fn highest_given(&self) -> u64 {
        *self.highest.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(id: &str, hash: &str) -> Device {
        Device { id: id.into(), name: "phone".into(), hash: hash.into(), paired: 1, seen: 1, remote: false, grant: None }
    }

    fn remote(id: &str, hash: &str, grant: Grant) -> Device {
        Device { remote: true, grant: Some(grant), ..device(id, hash) }
    }

    #[test]
    fn a_new_remote_takes_the_place_of_every_earlier_one_and_of_no_ordinary_device() {
        let devices = MemoryDevices::new();
        devices.add(device("d1", "a")).unwrap();
        devices.replace_remote(remote("d2", "b", Grant::Watch)).unwrap();
        assert_eq!(devices.list().iter().map(|one| one.id.as_str()).collect::<Vec<_>>(), ["d1", "d2"]);
        devices.replace_remote(remote("d3", "c", Grant::Control)).unwrap();
        assert_eq!(devices.list(), [device("d1", "a"), remote("d3", "c", Grant::Control)]);
        assert_eq!(devices.find("b"), None, "the replaced one's token finds nobody");
        assert_eq!(devices.find("a").map(|found| found.id), Some("d1".to_string()), "the ordinary one stays");
        // Its id is never given again, as a forgotten one's is not.
        assert_eq!(next_id(&devices.list(), devices.highest_given()), "d4");
        devices.forget("d3").unwrap();
        assert_eq!(next_id(&devices.list(), devices.highest_given()), "d4");
        assert!(devices.replace_remote(remote("d1", "z", Grant::Watch)).is_err(), "an id already paired");
        assert_eq!(devices.list(), [device("d1", "a")]);
    }

    #[test]
    fn two_remotes_left_by_a_list_written_by_hand_are_both_replaced() {
        let by_hand = vec![remote("d1", "a", Grant::Watch), device("d2", "b"), remote("d3", "c", Grant::Control)];
        let after = with_remote_replaced(by_hand, remote("d4", "d", Grant::Watch));
        assert_eq!(after, [device("d2", "b"), remote("d4", "d", Grant::Watch)]);
    }

    #[test]
    fn an_ordinary_device_is_kept_as_it_was_before_there_were_grants_and_an_old_list_reads_back() {
        let kept = serde_json::to_string(&device("d1", "a")).unwrap();
        assert_eq!(kept, r#"{"id":"d1","name":"phone","hash":"a","paired":1,"seen":1}"#);
        assert_eq!(serde_json::from_str::<Device>(&kept).unwrap(), device("d1", "a"));
        let kept = serde_json::to_string(&remote("d2", "b", Grant::Watch)).unwrap();
        assert_eq!(kept, r#"{"id":"d2","name":"phone","hash":"b","paired":1,"seen":1,"remote":true,"grant":"watch"}"#);
        assert_eq!(serde_json::from_str::<Device>(&kept).unwrap(), remote("d2", "b", Grant::Watch));
        // A grant that is no grant does not read: nobody is let in by a word made up.
        assert!(serde_json::from_str::<Device>(r#"{"id":"d2","name":"phone","hash":"b","paired":1,"seen":1,"grant":"admin"}"#).is_err());
    }

    #[test]
    fn a_grant_is_changed_in_the_list_and_only_for_the_device_named() {
        let devices = MemoryDevices::new();
        devices.add(device("d1", "a")).unwrap();
        devices.replace_remote(remote("d2", "b", Grant::Control)).unwrap();
        devices.grant("d2", Some(Grant::Watch)).unwrap();
        assert_eq!(devices.list(), [device("d1", "a"), remote("d2", "b", Grant::Watch)]);
        assert!(devices.grant("d9", Some(Grant::Control)).unwrap_err().contains("No paired device"));
    }

    #[test]
    fn the_next_id_is_one_past_the_highest() {
        assert_eq!(next_id(&[], 0), "d1");
        assert_eq!(next_id(&[device("d1", "a"), device("d7", "b"), device("x", "c")], 0), "d8");
        assert_eq!(next_id(&[device("d1", "a")], 4), "d5");
    }

    #[test]
    fn a_forgotten_devices_id_is_never_given_again() {
        let devices = MemoryDevices::new();
        devices.add(device("d1", "a")).unwrap();
        devices.forget("d1").unwrap();
        assert_eq!(next_id(&devices.list(), devices.highest_given()), "d2");
    }

    #[test]
    fn a_name_is_cleaned_and_cut() {
        assert_eq!(clean_name("  Sam's phone\n"), "Sam's phone");
        assert_eq!(clean_name("\u{7}\t "), "A device");
        assert_eq!(clean_name(&"x".repeat(100)).chars().count(), MOST_NAME);
    }

    #[test]
    fn a_name_with_direction_marks_is_cleaned() {
        assert_eq!(clean_name("Sam\u{202E} enohp"), "Sam enohp");
        assert_eq!(clean_name("\u{200B}\u{2066}"), "A device");
    }

    #[test]
    fn a_device_is_found_by_its_hash_until_it_is_forgotten() {
        let devices = MemoryDevices::new();
        devices.add(device("d1", "abc")).unwrap();
        assert_eq!(devices.find("abc").map(|found| found.id), Some("d1".to_string()));
        devices.forget("d1").unwrap();
        assert_eq!(devices.find("abc"), None);
        assert!(devices.forget("d1").unwrap_err().contains("No paired device"));
    }

    #[test]
    fn the_same_id_is_not_added_twice() {
        let devices = MemoryDevices::new();
        devices.add(device("d1", "a")).unwrap();
        assert!(devices.add(device("d1", "b")).is_err());
        assert_eq!(devices.list().len(), 1);
    }

    #[test]
    fn seen_notes_the_time() {
        let devices = MemoryDevices::new();
        devices.add(device("d1", "a")).unwrap();
        devices.seen("d1", 99);
        devices.seen("d9", 99);
        assert_eq!(devices.list()[0].seen, 99);
    }
}
