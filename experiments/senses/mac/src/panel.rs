//! panel.rs: the window. Plain AppKit, laid out by hand: it is an experiment's.

use std::path::Path;
use std::time::Instant;

use channels::{Ask, Got, Host, Sense, State, TABLE, state_without};
use dispatch2::run_on_main;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{AnyThread, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSApplicationDelegate, NSBackingStoreType, NSButton, NSColor, NSFont, NSImage, NSImageView, NSTextField,
    NSView, NSWindow, NSWindowStyleMask,
};
use objc2_foundation::{NSData, NSInteger, NSPoint, NSRect, NSSize, NSString};
use senses_mac::given::Board;
use senses_mac::{senses, wait};

const WIDTH: f64 = 860.0;
const ROW: f64 = 44.0;
/// The room under the rows for a picture that came.
const SHOWN: f64 = 190.0;
/// A view is found again by its number: the row's place, plus which of its views it is.
const STATE: NSInteger = 1000;
const CAME: NSInteger = 2000;
const PICTURE: NSInteger = 3000;

define_class!(
    // SAFETY: NSObject asks nothing of a subclass, and this one has no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    struct Pressed;

    unsafe impl NSObjectProtocol for Pressed {}

    unsafe impl NSApplicationDelegate for Pressed {
        #[unsafe(method(applicationShouldTerminateAfterLastWindowClosed:))]
        fn ends_with_its_window(&self, _app: &NSApplication) -> bool {
            true
        }
    }

    impl Pressed {
        #[unsafe(method(tryIt:))]
        fn try_it(&self, button: &NSButton) {
            let place = button.tag() as usize;
            write(MainThreadMarker::from(self), CAME + button.tag(), "● on", Some(&NSColor::systemRedColor()));
            std::thread::spawn(move || run(place));
        }
    }
);

/// Opens the window and stays until it is closed. With a folder, it runs the check and ends.
pub fn open(check: Option<String>) {
    let main = MainThreadMarker::new().expect("a program starts on its main thread");
    let app = NSApplication::sharedApplication(main);
    // A check takes no place in the Dock and never comes to the front of what the person is doing.
    app.setActivationPolicy(if check.is_some() { NSApplicationActivationPolicy::Accessory } else { NSApplicationActivationPolicy::Regular });
    // SAFETY: NSObject's plain init.
    let pressed: Retained<Pressed> = unsafe { msg_send![Pressed::alloc(main), init] };
    app.setDelegate(Some(ProtocolObject::from_ref(&*pressed)));
    let window = draw(main, &pressed);
    if check.is_some() {
        window.orderBack(None);
    } else {
        window.center();
        window.makeKeyAndOrderFront(None);
        app.activate();
    }
    std::thread::spawn(move || {
        show_states();
        let Some(folder) = check else { return };
        // The window is drawn by the time its picture is taken.
        std::thread::sleep(std::time::Duration::from_millis(500));
        let ended = crate::silent_check(Path::new(&folder));
        if let Err(why) = &ended {
            eprintln!("{why}");
        }
        std::process::exit(ended.is_err() as i32);
    });
    app.run();
}

fn draw(main: MainThreadMarker, pressed: &Pressed) -> Retained<NSWindow> {
    let height = SHOWN + ROW * TABLE.len() as f64 + 12.0;
    let frame = NSRect::new(NSPoint::new(80.0, 80.0), NSSize::new(WIDTH, height));
    let style = NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::Miniaturizable;
    // SAFETY: the window is kept by the caller and not freed when closed.
    let window = unsafe {
        let window = NSWindow::initWithContentRect_styleMask_backing_defer(NSWindow::alloc(main), frame, style, NSBackingStoreType::Buffered, false);
        window.setReleasedWhenClosed(false);
        window
    };
    window.setTitle(&NSString::from_str("dry senses: what this app can take in and give out"));
    let view = window.contentView().expect("a titled window has a content view");
    for (place, row) in TABLE.iter().enumerate() {
        let tag = place as NSInteger;
        let y = height - ROW * (place + 1) as f64 - 6.0;
        label(main, &view, row.name, (12.0, y + 18.0, 100.0), 0).setFont(Some(&NSFont::boldSystemFontOfSize(12.0)));
        label(main, &view, row.says, (112.0, y + 18.0, 330.0), 0);
        let kind = format!("{:?} · {:?}", row.way, row.kind).to_lowercase();
        let how = row.on(Host::Mac).map_or("", |works| works.how);
        label(main, &view, &format!("{kind} · {how}"), (112.0, y + 2.0, 430.0), 0).setTextColor(Some(&NSColor::secondaryLabelColor()));
        label(main, &view, "", (450.0, y + 18.0, 320.0), STATE + tag);
        label(main, &view, "", (545.0, y + 2.0, 300.0), CAME + tag);
        if senses(true, Board::Persons).iter().any(|sense| sense.name() == row.name) {
            // SAFETY: the target outlives the window, and answers `tryIt:`.
            let button = unsafe {
                NSButton::buttonWithTitle_target_action(&NSString::from_str("Try"), Some(AsRef::<AnyObject>::as_ref(pressed)), Some(sel!(tryIt:)), main)
            };
            button.setFrame(NSRect::new(NSPoint::new(780.0, y + 12.0), NSSize::new(70.0, 26.0)));
            button.setTag(tag);
            view.addSubview(&button);
        }
    }
    let well = NSImageView::new(main);
    well.setFrame(NSRect::new(NSPoint::new(12.0, 10.0), NSSize::new(WIDTH - 24.0, SHOWN - 16.0)));
    well.setTag(PICTURE);
    view.addSubview(&well);
    window
}

fn label(main: MainThreadMarker, view: &NSView, words: &str, (x, y, width): (f64, f64, f64), tag: NSInteger) -> Retained<NSTextField> {
    let label = NSTextField::labelWithString(&NSString::from_str(words), main);
    label.setFrame(NSRect::new(NSPoint::new(x, y), NSSize::new(width, 17.0)));
    label.setFont(Some(&NSFont::systemFontOfSize(11.0)));
    label.setTag(tag);
    // A long reason is read whole by resting on it.
    label.setToolTip(Some(&NSString::from_str(words)));
    view.addSubview(&label);
    label
}

fn run(place: usize) {
    let senses = senses(true, Board::Persons);
    let Some(sense) = senses.iter().find(|sense| sense.name() == TABLE[place].name) else { return };
    let asked = Instant::now();
    let came = wait(sense.run(&Ask::default())).map(|got| got.with("took", format!("{} ms", asked.elapsed().as_millis())));
    let (words, picture) = match came {
        Ok(got) => (facts(&got), got.mime.starts_with("image/").then_some(got.bytes)),
        Err(why) => (why, None),
    };
    run_on_main(|main| {
        write(main, CAME + place as NSInteger, &words, None);
        if let Some(picture) = picture {
            show(main, &picture);
        }
    });
    show_states();
}

fn facts(got: &Got) -> String {
    let facts: Vec<String> = got.facts.iter().map(|fact| format!("{} {}", fact.name, fact.value)).collect();
    if got.words.is_empty() { facts.join(" · ") } else { format!("{} · {}", got.words, facts.join(" · ")) }
}

/// Asks every channel where it stands and writes it down. Away from the main thread: some answers wait.
fn show_states() {
    let senses: Vec<Box<dyn Sense>> = senses(true, Board::Persons);
    for (place, row) in TABLE.iter().enumerate() {
        let state = senses.iter().find(|sense| sense.name() == row.name).map_or_else(|| state_without(row, Host::Mac), |sense| wait(sense.state()));
        run_on_main(|main| {
            let color = match state {
                State::Ready => NSColor::systemGreenColor(),
                State::WillAsk(_) => NSColor::systemOrangeColor(),
                State::Refused(_) => NSColor::systemRedColor(),
                State::NotHere(_) => NSColor::secondaryLabelColor(),
            };
            let (word, why) = state.words();
            let words = if why.is_empty() { word.to_string() } else { format!("{word}: {why}") };
            write(main, STATE + place as NSInteger, &words, Some(&color));
        });
    }
}

fn found(main: MainThreadMarker, tag: NSInteger) -> Option<Retained<NSView>> {
    NSApplication::sharedApplication(main).windows().iter().find_map(|window| window.contentView()?.viewWithTag(tag))
}

fn write(main: MainThreadMarker, tag: NSInteger, words: &str, color: Option<&NSColor>) {
    let Some(label) = found(main, tag).and_then(|view| view.downcast::<NSTextField>().ok()) else { return };
    label.setStringValue(&NSString::from_str(words));
    label.setToolTip(Some(&NSString::from_str(words)));
    label.setTextColor(Some(color.unwrap_or(&NSColor::labelColor())));
}

fn show(main: MainThreadMarker, picture: &[u8]) {
    let Some(well) = found(main, PICTURE).and_then(|view| view.downcast::<NSImageView>().ok()) else { return };
    well.setImage(NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(picture)).as_deref());
}
