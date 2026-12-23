//! given.rs: what the person hands over: a file they pick, what they have copied.

use channels::{Ask, Got, Sense, Soon, State};
use dispatch2::run_on_main;
use objc2::rc::Retained;
use objc2_app_kit::{NSModalResponseOK, NSOpenPanel, NSPasteboard, NSPasteboardAccessBehavior, NSPasteboardTypePNG, NSPasteboardTypeString};
use objc2_foundation::NSString;

/// Which clipboard: the person's, or one of this name that only a test sees.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Board {
    Persons,
    Private(&'static str),
}

impl Board {
    pub fn open(self) -> Retained<NSPasteboard> {
        match self {
            Board::Persons => NSPasteboard::generalPasteboard(),
            Board::Private(name) => NSPasteboard::pasteboardWithName(&NSString::from_str(name)),
        }
    }
}

pub struct Pick;
pub struct Paste(pub Board);

impl Sense for Pick {
    fn name(&self) -> &'static str {
        "file"
    }

    fn state(&self) -> Soon<'_, State> {
        Box::pin(async { State::WillAsk("you pick the file, each time".into()) })
    }

    fn run<'a>(&'a self, _: &'a Ask) -> Soon<'a, Result<Got, String>> {
        Box::pin(async {
            let picked = run_on_main(|main| {
                let panel = NSOpenPanel::openPanel(main);
                let is_picked = panel.runModal() == NSModalResponseOK;
                panel.URL().filter(|_| is_picked).and_then(|url| url.path()).map(|path| path.to_string())
            });
            let path = picked.ok_or("no file was picked")?;
            let file = std::fs::read(&path).map_err(|problem| format!("{path}: {problem}"))?;
            let name = path.rsplit('/').next().unwrap_or(&path).to_string();
            Ok(Got::of(mime(&name), file).with("name", name))
        })
    }
}

impl Sense for Paste {
    fn name(&self) -> &'static str {
        "paste"
    }

    fn state(&self) -> Soon<'_, State> {
        Box::pin(async {
            // Asked of the system: it does not read what was copied.
            match self.0.open().accessBehavior() {
                NSPasteboardAccessBehavior::AlwaysAllow => State::Ready,
                NSPasteboardAccessBehavior::AlwaysDeny => {
                    State::Refused("reading what you copied is off for this app (System Settings, Privacy & Security)".into())
                }
                _ => State::WillAsk("macOS may ask before this app reads what you copied elsewhere".into()),
            }
        })
    }

    fn run<'a>(&'a self, _: &'a Ask) -> Soon<'a, Result<Got, String>> {
        Box::pin(async {
            let board = self.0.open();
            // SAFETY: constants of the framework.
            let (picture, words) = unsafe { (board.dataForType(NSPasteboardTypePNG), board.stringForType(NSPasteboardTypeString)) };
            if let Some(picture) = picture {
                return Ok(Got::of("image/png", picture.to_vec()));
            }
            let words = words.ok_or("nothing copied that this reads: words, or a PNG picture")?.to_string();
            let count = words.chars().count();
            Ok(Got::words(words).with("letters", count))
        })
    }
}

/// What a file is, by the end of its name.
fn mime(name: &str) -> &'static str {
    match name.rsplit('.').next().map(str::to_lowercase).as_deref() {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("heic") => "image/heic",
        Some("wav") => "audio/wav",
        Some("txt" | "md") => "text/plain",
        Some("pdf") => "application/pdf",
        _ => "application/octet-stream",
    }
}
