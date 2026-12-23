//! mark.rs: how the person sees that the hands are on, and how they stop them.

use std::cell::RefCell;
use std::ffi::c_void;
use std::ptr::{NonNull, null_mut};

use block2::RcBlock;
use dispatch2::{MainThreadBound, run_on_main};
use hands::Rect;
use hands::session::Stop;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSBackingStoreType, NSBox, NSBoxType, NSColor, NSEvent, NSEventMask, NSFloatingWindowLevel, NSFont, NSPanel, NSTextField, NSTitlePosition, NSWindow,
    NSWindowOrderingMode, NSWindowStyleMask,
};
use objc2_core_graphics::{CGDisplayBounds, CGMainDisplayID};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

const ESCAPE: u16 = 53;
/// How far the red line stands outside the window, and the room for the words over it.
const AROUND: f64 = 4.0;
const WORDS: f64 = 20.0;

const OTHERS: &str = "  dry's hands are on · Esc stops them  ";
const OWN: &str = "  dry works in its own window  ";

/// A red line around the window being worked in, letting every press through. Gone when it is dropped.
pub struct Mark {
    panel: MainThreadBound<Retained<NSPanel>>,
    /// The window of this program it stays right above; none: it lies over everything.
    own: Option<u32>,
}

impl Mark {
    /// Around another app's window, or around the window of this program with this number.
    pub fn new(own: Option<u32>) -> Self {
        run_on_main(|main| {
            let panel = draw(main, if own.is_some() { OWN } else { OTHERS });
            if own.is_none() {
                panel.setLevel(NSFloatingWindowLevel);
            }
            Mark { panel: MainThreadBound::new(panel, main), own }
        })
    }

    pub fn around(&self, window: Rect) {
        self.panel.get_on_main(|panel| {
            let height = CGDisplayBounds(CGMainDisplayID()).size.height;
            let origin = NSPoint::new(window.x - AROUND, height - window.y - window.height - AROUND);
            let size = NSSize::new(window.width + 2.0 * AROUND, window.height + 2.0 * AROUND + WORDS);
            panel.setFrame_display(NSRect::new(origin, size), true);
            match self.own {
                Some(number) => panel.orderWindow_relativeTo(NSWindowOrderingMode::Above, number as isize),
                // In front of everything without taking the keyboard.
                None => panel.orderFrontRegardless(),
            }
        });
    }

    /// Its own window's number.
    pub fn number(&self) -> u32 {
        self.panel.get_on_main(|panel| panel.windowNumber() as u32)
    }
}

impl Drop for Mark {
    fn drop(&mut self) {
        self.panel.get_on_main(|panel| panel.orderOut(None));
    }
}

fn draw(main: MainThreadMarker, says: &str) -> Retained<NSPanel> {
    let frame = NSRect::new(NSPoint::ZERO, NSSize::new(200.0, 100.0));
    let style = NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel;
    let panel = NSPanel::initWithContentRect_styleMask_backing_defer(NSPanel::alloc(main), frame, style, NSBackingStoreType::Buffered, false);
    // SAFETY: kept by `Mark`, and not freed when closed.
    unsafe { panel.setReleasedWhenClosed(false) };
    panel.setOpaque(false);
    panel.setBackgroundColor(Some(&NSColor::clearColor()));
    panel.setIgnoresMouseEvents(true);
    let line = NSBox::new(main);
    line.setBoxType(NSBoxType::Custom);
    line.setTitlePosition(NSTitlePosition::NoTitle);
    line.setBorderColor(&NSColor::systemRedColor());
    line.setBorderWidth(3.0);
    line.setFillColor(&NSColor::clearColor());
    let words = NSTextField::labelWithString(&NSString::from_str(says), main);
    words.setFont(Some(&NSFont::boldSystemFontOfSize(12.0)));
    words.setTextColor(Some(&NSColor::whiteColor()));
    words.setBackgroundColor(Some(&NSColor::systemRedColor()));
    words.setDrawsBackground(true);
    words.sizeToFit();
    let content = panel.contentView().expect("a panel has a content view");
    line.setFrame(content.bounds());
    line.setAutoresizingMask(objc2_app_kit::NSAutoresizingMaskOptions::ViewWidthSizable | objc2_app_kit::NSAutoresizingMaskOptions::ViewHeightSizable);
    words.setFrameOrigin(NSPoint::new(0.0, content.bounds().size.height - words.frame().size.height));
    words.setAutoresizingMask(objc2_app_kit::NSAutoresizingMaskOptions::ViewMinYMargin);
    content.addSubview(&line);
    content.addSubview(&words);
    panel
}

/// Listens for the Escape key as widely as the hands reach, for as long as it is held.
pub enum Escape {
    /// Inside this program: while its own window is worked in, the person's Escape elsewhere is theirs.
    Inside(MainThreadBound<Retained<AnyObject>>),
    /// Everywhere on the Mac. Meanwhile no other app gets the key.
    Everywhere(MainThreadBound<HotKey>),
}

impl Escape {
    pub fn inside(stop: Stop) -> Result<Self, String> {
        run_on_main(|main| {
            let heard = RcBlock::new(move |event: NonNull<NSEvent>| {
                // SAFETY: live inside this call, and given on unchanged.
                if unsafe { event.as_ref() }.keyCode() == ESCAPE {
                    stop.now();
                }
                event.as_ptr()
            });
            // SAFETY: the block returns the event it was given.
            let listening = unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::KeyDown, &heard) };
            listening.map(|listening| Escape::Inside(MainThreadBound::new(listening, main))).ok_or("the Escape key could not be listened for".into())
        })
    }

    pub fn everywhere(stop: Stop) -> Result<Self, String> {
        run_on_main(|main| Ok(Escape::Everywhere(MainThreadBound::new(HotKey::new(stop, main)?, main))))
    }
}

impl Drop for Escape {
    fn drop(&mut self) {
        match self {
            // SAFETY: what `addLocalMonitor…` gave, removed once.
            Escape::Inside(listening) => listening.get_on_main(|listening| unsafe { NSEvent::removeMonitor(listening) }),
            Escape::Everywhere(key) => key.get_on_main(HotKey::remove),
        }
    }
}

// The one way to hear a key everywhere without a permission is this old part of macOS, which no
// binding crate here has.
type Handler = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i32;

#[repr(C)]
struct EventKind {
    class: u32,
    kind: u32,
}

#[repr(C)]
struct KeyId {
    signature: u32,
    id: u32,
}

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn GetApplicationEventTarget() -> *mut c_void;
    fn InstallEventHandler(target: *mut c_void, handler: Handler, count: usize, kinds: *const EventKind, user: *mut c_void, made: *mut *mut c_void) -> i32;
    fn RemoveEventHandler(handler: *mut c_void) -> i32;
    fn RegisterEventHotKey(code: u32, modifiers: u32, id: KeyId, target: *mut c_void, options: u32, made: *mut *mut c_void) -> i32;
    fn UnregisterEventHotKey(key: *mut c_void) -> i32;
}

const KEYBOARD: u32 = u32::from_be_bytes(*b"keyb");
const HOT_KEY_PRESSED: u32 = 5;

pub struct HotKey {
    key: *mut c_void,
    handler: *mut c_void,
    /// What the handler sets. Freed after the handler is removed.
    stop: RefCell<Option<Box<Stop>>>,
}

unsafe extern "C" fn pressed(_: *mut c_void, _: *mut c_void, stop: *mut c_void) -> i32 {
    // SAFETY: the box that `HotKey` keeps until after this handler is gone.
    unsafe { &*stop.cast::<Stop>() }.now();
    0
}

impl HotKey {
    fn new(stop: Stop, _main: MainThreadMarker) -> Result<Self, String> {
        let stop = Box::new(stop);
        let (mut key, mut handler) = (null_mut(), null_mut());
        let kind = EventKind { class: KEYBOARD, kind: HOT_KEY_PRESSED };
        // SAFETY: Apple's documented calls, on the main thread; `stop` stays at its address in the box.
        unsafe {
            let user = (&raw const *stop).cast_mut().cast();
            let made = InstallEventHandler(GetApplicationEventTarget(), pressed, 1, &kind, user, &mut handler);
            if made != 0 {
                return Err(format!("the Escape key could not be listened for (error {made})"));
            }
            let made =
                RegisterEventHotKey(ESCAPE as u32, 0, KeyId { signature: u32::from_be_bytes(*b"dryh"), id: 1 }, GetApplicationEventTarget(), 0, &mut key);
            if made != 0 {
                RemoveEventHandler(handler);
                return Err(format!("another program holds the Escape key (error {made})"));
            }
        }
        Ok(HotKey { key, handler, stop: RefCell::new(Some(stop)) })
    }

    fn remove(&self) {
        // SAFETY: both were made by `new`, and are given back once, as the box is taken once.
        if let Some(stop) = self.stop.borrow_mut().take() {
            unsafe {
                UnregisterEventHotKey(self.key);
                RemoveEventHandler(self.handler);
            }
            drop(stop);
        }
    }
}

/// A plain window of this program, for the pages that need one.
pub fn window(main: MainThreadMarker, title: &str, at: NSRect) -> Retained<NSWindow> {
    let style = NSWindowStyleMask::Titled | NSWindowStyleMask::Closable;
    // SAFETY: kept by the caller, and not freed when closed.
    let window = unsafe {
        let window = NSWindow::initWithContentRect_styleMask_backing_defer(NSWindow::alloc(main), at, style, NSBackingStoreType::Buffered, false);
        window.setReleasedWhenClosed(false);
        window
    };
    window.setTitle(&NSString::from_str(title));
    window
}
