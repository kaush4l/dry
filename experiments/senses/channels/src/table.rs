//! table.rs: the one list of channels. A row says what it is, not whether it works now: that is asked.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Way {
    In,
    Out,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Text,
    Picture,
    Sound,
    Video,
    File,
    Place,
    Pointer,
    Keys,
    Clipboard,
    Notification,
    Speech,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Host {
    Browser,
    Mac,
}

/// What has to be there first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Need {
    /// The system asks the person once, by this name in its settings.
    Permission(&'static str),
    /// The person has to press or pick, every time.
    Press,
    Device(&'static str),
}

/// How a channel works on one host.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Works {
    pub host: Host,
    pub needs: &'static [Need],
    /// How it is captured or given.
    pub how: &'static str,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Channel {
    pub name: &'static str,
    pub way: Way,
    pub kind: Kind,
    pub says: &'static str,
    pub works: &'static [Works],
    /// Why it does not work on the hosts `works` leaves out; empty when it leaves none out.
    pub absent: &'static str,
}

impl Channel {
    pub fn on(&self, host: Host) -> Option<&Works> {
        self.works.iter().find(|works| works.host == host)
    }
}

pub fn row(name: &str) -> Option<&'static Channel> {
    TABLE.iter().find(|row| row.name == name)
}

use Host::{Browser, Mac};
use Need::{Device, Permission, Press};
use Way::{In, Out};

pub const TABLE: &[Channel] = &[
    Channel {
        name: "own window",
        way: In,
        kind: Kind::Picture,
        says: "A picture of what this app itself shows",
        works: &[Works { host: Mac, needs: &[], how: "ScreenCaptureKit, over this process's own windows only" }],
        absent: "a page cannot take its own picture without the screen question; one that draws on a canvas can read the canvas",
    },
    Channel {
        name: "screen",
        way: In,
        kind: Kind::Picture,
        says: "A picture of another window, a tab or a display",
        works: &[
            Works { host: Browser, needs: &[Press], how: "getDisplayMedia: the browser's own picker, one frame, then stopped" },
            Works { host: Mac, needs: &[Permission("Screen & System Audio Recording")], how: "ScreenCaptureKit, one still" },
        ],
        absent: "",
    },
    Channel {
        name: "camera",
        way: In,
        kind: Kind::Picture,
        says: "One picture from the camera",
        works: &[
            Works { host: Browser, needs: &[Permission("camera"), Device("camera")], how: "getUserMedia, one frame, then stopped" },
            Works { host: Mac, needs: &[Permission("Camera"), Device("camera")], how: "AVFoundation photo output, then stopped" },
        ],
        absent: "",
    },
    Channel {
        name: "film",
        way: In,
        kind: Kind::Video,
        says: "A few seconds from the camera, without sound",
        works: &[Works { host: Browser, needs: &[Permission("camera"), Device("camera")], how: "getUserMedia into MediaRecorder" }],
        absent: "left out: no model here takes video, so stills do the same work",
    },
    Channel {
        name: "microphone",
        way: In,
        kind: Kind::Sound,
        says: "A few seconds of sound, with its level",
        works: &[
            Works { host: Browser, needs: &[Permission("microphone"), Device("microphone")], how: "getUserMedia into MediaRecorder, kept as 16 kHz WAV" },
            Works { host: Mac, needs: &[Permission("Microphone"), Device("microphone")], how: "AVAudioRecorder, 16 kHz WAV" },
        ],
        absent: "",
    },
    Channel {
        name: "file",
        way: In,
        kind: Kind::File,
        says: "A file or a photo the person picks",
        works: &[Works { host: Browser, needs: &[Press], how: "the browser's file picker" }, Works { host: Mac, needs: &[Press], how: "the Mac's open panel" }],
        absent: "",
    },
    Channel {
        name: "paste",
        way: In,
        kind: Kind::Clipboard,
        says: "What the person has copied: words or a picture",
        works: &[
            Works { host: Browser, needs: &[Press], how: "the page's paste event (⌘V), which needs no permission" },
            Works { host: Mac, needs: &[Press], how: "NSPasteboard; newer systems may ask before a program reads it" },
        ],
        absent: "",
    },
    Channel {
        name: "place",
        way: In,
        kind: Kind::Place,
        says: "Where this device is",
        works: &[Works { host: Browser, needs: &[Permission("location")], how: "geolocation, one reading" }],
        absent: "left out on the Mac: possible with CoreLocation, no use named yet",
    },
    Channel {
        name: "elements",
        way: In,
        kind: Kind::Text,
        says: "The buttons, fields and words of a window, each with its place",
        works: &[
            Works { host: Browser, needs: &[], how: "the document of this page's own preview, nothing outside the page" },
            Works { host: Mac, needs: &[Permission("Accessibility")], how: "the accessibility API; experiments/hands" },
        ],
        absent: "",
    },
    Channel {
        name: "copy",
        way: Out,
        kind: Kind::Clipboard,
        says: "Puts words on the clipboard",
        works: &[Works { host: Browser, needs: &[Press], how: "navigator.clipboard.writeText" }, Works { host: Mac, needs: &[], how: "NSPasteboard" }],
        absent: "",
    },
    Channel {
        name: "notification",
        way: Out,
        kind: Kind::Notification,
        says: "A notice outside the app",
        works: &[
            Works { host: Browser, needs: &[Permission("notifications")], how: "the Notification API" },
            Works { host: Mac, needs: &[Permission("Notifications")], how: "UserNotifications; only from a bundled app" },
        ],
        absent: "",
    },
    Channel {
        name: "speech",
        way: Out,
        kind: Kind::Speech,
        says: "Words said aloud",
        works: &[
            Works { host: Browser, needs: &[Press], how: "speechSynthesis" },
            Works { host: Mac, needs: &[], how: "AVSpeechSynthesizer, aloud or into a sound clip" },
        ],
        absent: "",
    },
    Channel {
        name: "pointer",
        way: Out,
        kind: Kind::Pointer,
        says: "Move, click, drag and scroll",
        works: &[
            Works { host: Browser, needs: &[], how: "events in this page's own preview, nothing outside the page" },
            Works { host: Mac, needs: &[Press, Permission("Accessibility")], how: "CGEvent to one process; experiments/hands" },
        ],
        absent: "",
    },
    Channel {
        name: "keys",
        way: Out,
        kind: Kind::Keys,
        says: "Type words and press keys",
        works: &[
            Works { host: Browser, needs: &[], how: "events in this page's own preview, nothing outside the page" },
            Works { host: Mac, needs: &[Press, Permission("Accessibility")], how: "CGEvent to one process; experiments/hands" },
        ],
        absent: "",
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_has_its_own_name_and_says_why_where_it_is_absent() {
        for (place, row) in TABLE.iter().enumerate() {
            assert!(TABLE[..place].iter().all(|other| other.name != row.name), "{} twice", row.name);
            let is_everywhere = row.on(Browser).is_some() && row.on(Mac).is_some();
            assert_eq!(is_everywhere, row.absent.is_empty(), "{}", row.name);
        }
    }
}
