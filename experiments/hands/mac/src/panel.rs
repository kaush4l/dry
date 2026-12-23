//! panel.rs: the window of the person: which app, what for, Start. One press starts one session.

use std::path::PathBuf;

use hands::{App, End, Rules, Session, Sight, StartedBy, run};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationOptions, NSApplicationActivationPolicy, NSApplicationDelegate, NSButton, NSPopUpButton, NSRunningApplication,
    NSTextField, NSView, NSWindow, NSWorkspace,
};
use objc2_application_services::{AXIsProcessTrustedWithOptions, kAXTrustedCheckOptionPrompt};
use objc2_core_foundation::{CFBoolean, CFDictionary};
use objc2_core_graphics::{CGPreflightScreenCaptureAccess, CGRequestScreenCaptureAccess};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
use senses_mac::wait;

use crate::body::{Hands, Reach, about};
use crate::mark::{Escape, Mark, window};
use crate::mind::mind;
use crate::reach::{may_control, on_main};

struct Parts {
    window: Retained<NSWindow>,
    apps: Retained<NSPopUpButton>,
    goal: Retained<NSTextField>,
    said: Retained<NSTextField>,
    start: Retained<NSButton>,
}

define_class!(
    // SAFETY: NSObject asks nothing of a subclass, and this one has no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = std::cell::OnceCell<Parts>]
    struct Pressed;

    unsafe impl NSObjectProtocol for Pressed {}

    unsafe impl NSApplicationDelegate for Pressed {
        #[unsafe(method(applicationShouldTerminateAfterLastWindowClosed:))]
        fn ends_with_its_window(&self, _app: &NSApplication) -> bool {
            true
        }
    }

    impl Pressed {
        /// The only place that makes macOS ask.
        #[unsafe(method(askMacOS:))]
        fn ask_macos(&self, _button: &NSButton) {
            // SAFETY: a constant of the framework, and a dictionary of the one setting it documents.
            unsafe {
                let wanted = CFDictionary::from_slices(&[kAXTrustedCheckOptionPrompt], &[CFBoolean::new(true)]);
                AXIsProcessTrustedWithOptions(Some(wanted.as_opaque()));
            }
            CGRequestScreenCaptureAccess();
        }

        #[unsafe(method(start:))]
        fn start(&self, _button: &NSButton) {
            let Some(parts) = self.ivars().get() else { return };
            if let Some(why) = missing() {
                return parts.said.setStringValue(&NSString::from_str(&why));
            }
            let pid = parts.apps.selectedTag() as i32;
            if pid == 0 {
                return parts.said.setStringValue(&NSString::from_str("Pick the app first."));
            }
            let goal = parts.goal.stringValue().to_string();
            // Off while it works, so one press is one session.
            parts.start.setEnabled(false);
            std::thread::spawn(move || {
                let ended = session(pid, &goal);
                on_main(move |main| ended_with(main, &ended));
            });
        }
    }
);

/// What macOS has not allowed yet, in a sentence.
fn missing() -> Option<String> {
    match (may_control(), CGPreflightScreenCaptureAccess()) {
        (true, true) => None,
        (control, picture) => {
            let state = |is_on| if is_on { "on" } else { "off" };
            Some(format!("Off. macOS: Accessibility {}, Screen Recording {}. After turning them on, open this app again.", state(control), state(picture)))
        }
    }
}

fn session(pid: i32, goal: &str) -> String {
    let app: App = about(pid);
    // Listed by the person, just now, for this one session.
    let mut session = Session::new(Rules { apps: vec![app.bundle.clone()] }, StartedBy::ThePerson);
    let file: PathBuf = std::env::temp_dir().join(format!("dry-hands-{}.jsonl", std::process::id()));
    session.file = Some(file.clone());
    let _escape = match Escape::everywhere(session.stop.clone()) {
        Ok(escape) => escape,
        // No way to stop it is no session.
        Err(why) => return why,
    };
    let is_front =
        NSRunningApplication::runningApplicationWithProcessIdentifier(pid).is_some_and(|app| app.activateWithOptions(NSApplicationActivationOptions::empty()));
    if !is_front {
        return format!("{} did not come to the front", app.name);
    }
    std::thread::sleep(std::time::Duration::from_millis(800));
    let mut hands = Hands::new(Reach::Other(pid), 1600.0);
    hands.mark = Some(Mark::new(None));
    let end = wait(run(&mut hands, &mut mind("low"), goal, Sight::Both, &mut session));
    let said = match end {
        End::Said(words) => format!("It says: {words}"),
        End::Stopped => "You stopped it.".into(),
        End::Stuck(on) => format!("It got no further than {on}"),
        End::Failed(why) => why,
    };
    format!("{said}\n{} steps, written down in {}", session.log.len(), file.display())
}

fn ended_with(main: MainThreadMarker, words: &str) {
    let app = NSApplication::sharedApplication(main);
    let Some(pressed) = app.delegate().and_then(|delegate| delegate.downcast::<Pressed>().ok()) else { return };
    let Some(parts) = pressed.ivars().get() else { return };
    parts.said.setStringValue(&NSString::from_str(words));
    parts.start.setEnabled(true);
    parts.window.orderFrontRegardless();
}

pub fn open() {
    let main = MainThreadMarker::new().expect("a program starts on its main thread");
    let app = NSApplication::sharedApplication(main);
    app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
    // SAFETY: NSObject's plain init.
    let pressed: Retained<Pressed> = unsafe { msg_send![super(Pressed::alloc(main).set_ivars(std::cell::OnceCell::new())), init] };
    let parts = draw(main, &pressed);
    parts.window.center();
    parts.window.makeKeyAndOrderFront(None);
    // Fails only when set twice, and this is the one time.
    let _ = pressed.ivars().set(parts);
    app.setDelegate(Some(ProtocolObject::from_ref(&*pressed)));
    app.activate();
    app.run();
}

/// The same window behind every other, for a check to take its picture. Its buttons do nothing yet.
pub fn behind(main: MainThreadMarker) -> u32 {
    // SAFETY: NSObject's plain init.
    let pressed: Retained<Pressed> = unsafe { msg_send![super(Pressed::alloc(main).set_ivars(std::cell::OnceCell::new())), init] };
    let parts = draw(main, &pressed);
    parts.window.orderBack(None);
    parts.window.windowNumber() as u32
}

fn draw(main: MainThreadMarker, pressed: &Pressed) -> Parts {
    let at = |x: f64, y: f64, width: f64, height: f64| NSRect::new(NSPoint::new(x, y), NSSize::new(width, height));
    let window = window(main, "dry hands", at(0.0, 0.0, 560.0, 250.0));
    let view = window.contentView().expect("a titled window has a content view");
    let target: &AnyObject = pressed.as_ref();
    let button = |title: &str, does, frame| {
        // SAFETY: the target is the app's delegate, which lives as long as the app.
        let button = unsafe { NSButton::buttonWithTitle_target_action(&NSString::from_str(title), Some(target), Some(does), main) };
        button.setFrame(frame);
        view.addSubview(&button);
        button
    };
    let words = |text: &str, frame| {
        let words = NSTextField::wrappingLabelWithString(&NSString::from_str(text), main);
        words.setFrame(frame);
        view.addSubview(&words);
        words
    };
    words("The app it may work in, for this one session:", at(20.0, 214.0, 520.0, 18.0));
    let apps = NSPopUpButton::initWithFrame_pullsDown(NSPopUpButton::alloc(main), at(20.0, 184.0, 300.0, 26.0), false);
    // The first is no app, so none is listed before the person picks one.
    for (pid, name) in std::iter::once((0, "Pick an app".to_string())).chain(choices()) {
        apps.addItemWithTitle(&NSString::from_str(&name));
        if let Some(item) = apps.lastItem() {
            item.setTag(pid as isize);
        }
    }
    words("What it should do there:", at(20.0, 156.0, 520.0, 18.0));
    let goal = NSTextField::initWithFrame(NSTextField::alloc(main), at(20.0, 126.0, 520.0, 24.0));
    goal.setStringValue(&NSString::from_str("Type hello, then stop."));
    let said = words(&missing().unwrap_or("Ready. Escape stops it at any time.".into()), at(20.0, 14.0, 520.0, 64.0));
    for part in [&*apps as &NSView, &goal] {
        view.addSubview(part);
    }
    let start = button("Start", sel!(start:), at(20.0, 86.0, 90.0, 30.0));
    button("Ask macOS for the permissions", sel!(askMacOS:), at(120.0, 86.0, 230.0, 30.0));
    Parts { window, apps, goal, said, start }
}

/// The apps open now that could be listed: those with windows, less this one and the never ones.
fn choices() -> Vec<(i32, String)> {
    let own = std::process::id() as i32;
    let open = NSWorkspace::sharedWorkspace().runningApplications();
    let ordinary = open.iter().filter(|app| app.activationPolicy() == NSApplicationActivationPolicy::Regular && app.processIdentifier() != own);
    let known = ordinary.map(|app| about(app.processIdentifier()));
    known.filter(|app| Rules { apps: vec![app.bundle.clone()] }.window(app, &[]).is_ok()).map(|app| (app.pid, app.name)).collect()
}
