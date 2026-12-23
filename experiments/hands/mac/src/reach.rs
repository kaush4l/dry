//! reach.rs: the two ways an event gets to a window, and what is checked before each one.
//!
//! | reach  | how the event travels                      | can it land elsewhere?                                  | permission    |
//! |--------|--------------------------------------------|---------------------------------------------------------|---------------|
//! | own    | handed to this program's own window object | no: it never leaves the program                         | none          |
//! | others | `CGEventPostToPid`, to one process         | no other process; checked to be in front and on top too | Accessibility |

use std::ffi::c_uchar;

use dispatch2::run_on_main;
use hands::{Point, Rect};
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2::sel;
use objc2_app_kit::{NSApplication, NSEvent, NSEventModifierFlags, NSEventType, NSWindow, NSWorkspace};
use objc2_application_services::AXIsProcessTrusted;
use objc2_core_foundation::CGRect;
use objc2_core_graphics::{CGDisplayBounds, CGEvent, CGMainDisplayID, CGPreflightPostEventAccess, CGWindowListCopyWindowInfo, CGWindowListOption};
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSPoint, NSString};

use crate::elements::is_secret_focused;
use crate::events::{Event, Pointer, for_the_system};

pub const NO_PERMISSION: &str = "macOS has not allowed this app to control others (System Settings, Privacy & Security, Accessibility)";

/// macOS lists the arrow of the mouse as a window too, over all others: it takes no press.
const THE_CURSOR: i64 = 2_147_483_630;

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    /// Whether some program is reading a password now: macOS then hides the keys from all others.
    fn IsSecureEventInputEnabled() -> c_uchar;
}

/// One window of the screen, as the system lists them: front first.
#[derive(Debug, Clone, PartialEq)]
pub struct Listed {
    pub number: u32,
    pub pid: i32,
    /// Higher lies over lower, whatever the order.
    pub layer: i64,
    pub at: Rect,
}

/// Whether macOS lets this app control others. It only looks: no question appears.
pub fn may_control() -> bool {
    // SAFETY: reads one flag.
    unsafe { AXIsProcessTrusted() && CGPreflightPostEventAccess() }
}

/// Everything that has to be true for this one event to reach only that window.
pub fn check_other(event: &Event, pid: i32, number: u32, frame: Rect) -> Result<(), String> {
    if !may_control() {
        return Err(NO_PERMISSION.into());
    }
    if front_app() != Some(pid) {
        return Err("another app came to the front: look again".into());
    }
    let windows = windows();
    let window = windows.iter().find(|window| window.number == number && window.pid == pid).ok_or("the window is gone: look again")?;
    if window.at != frame {
        return Err("the window moved: look again".into());
    }
    match event {
        Event::Pointer { at, .. } | Event::Wheel { at, .. } => {
            // This program's own mark lies over the window and lets every press through.
            let own = std::process::id() as i32;
            let top = windows.iter().find(|window| window.pid != own && window.layer != THE_CURSOR && window.at.holds(*at));
            if top.map(|window| window.pid) != Some(pid) {
                return Err("something else lies over that place: look again".into());
            }
        }
        Event::Key { .. } => {
            // SAFETY: reads one flag.
            if unsafe { IsSecureEventInputEnabled() } != 0 || is_secret_focused(pid)? {
                return Err("a password is being asked for: it is yours to fill in".into());
            }
        }
    }
    Ok(())
}

/// Sends one event to one process. Only after `check_other`.
pub fn to_other(event: &Event, pid: i32) -> Result<(), String> {
    let made = for_the_system(event)?;
    CGEvent::post_to_pid(pid, Some(&made));
    Ok(())
}

/// Hands one event to a window of this program. A number that is not one of its own finds nothing.
pub fn to_own(event: &Event, number: u32) -> Result<(), String> {
    run_on_main(|main| {
        let app = NSApplication::sharedApplication(main);
        let window = app.windowWithWindowNumber(number as isize).ok_or("the window is gone: look again")?;
        match event {
            Event::Pointer { what, at, clicks } => {
                let kind = match what {
                    Pointer::Moved => NSEventType::MouseMoved,
                    Pointer::Down => NSEventType::LeftMouseDown,
                    Pointer::Dragged => NSEventType::LeftMouseDragged,
                    Pointer::Up => NSEventType::LeftMouseUp,
                };
                let made = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
                    kind,
                    in_window(&window, *at),
                    NSEventModifierFlags::empty(),
                    now(),
                    number as isize,
                    None,
                    0,
                    *clicks as isize,
                    if *what == Pointer::Down { 1.0 } else { 0.0 },
                );
                // Into the queue, not straight to the window: a button that is held down waits there
                // for the letting go.
                let made = made.ok_or("the press could not be made")?;
                app.postEvent_atStart(&made, false);
            }
            Event::Wheel { at, .. } => {
                let made = NSEvent::eventWithCGEvent(&*for_the_system(event)?).ok_or("the scroll could not be made")?;
                // The event knows no window, so what lies under the place is asked here.
                let view = window.contentView().and_then(|view| view.hitTest(in_window(&window, *at))).ok_or("nothing there scrolls")?;
                view.scrollWheel(&made);
            }
            Event::Key { code, words, is_down, is_command } => {
                let made =
                    NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
                        if *is_down { NSEventType::KeyDown } else { NSEventType::KeyUp },
                        NSPoint::ZERO,
                        if *is_command { NSEventModifierFlags::Command } else { NSEventModifierFlags::empty() },
                        now(),
                        number as isize,
                        None,
                        &NSString::from_str(words),
                        &NSString::from_str(words),
                        false,
                        *code,
                    );
                let made = made.ok_or("the key could not be made")?;
                if *is_command && *is_down {
                    return command(&window, &made, words);
                }
                // To this window whether or not it is the one the person types in.
                window.sendEvent(&made);
            }
        }
        Ok(())
    })
}

/// A key with ⌘ held. A window that is not in front has no Edit menu to do it, so the field itself is
/// asked first, then the window's own shortcuts.
fn command(window: &NSWindow, made: &NSEvent, words: &str) -> Result<(), String> {
    let does = match words {
        "a" => sel!(selectAll:),
        "z" => sel!(undo:),
        _ => return Err(format!("⌘{words} does nothing here")),
    };
    // SAFETY: both take the sender and give nothing.
    let is_done = window.firstResponder().is_some_and(|field| unsafe { field.tryToPerform_with(does, None) });
    if is_done || window.performKeyEquivalent(made) { Ok(()) } else { Err(format!("⌘{words} does nothing here")) }
}

/// Seconds since the Mac started, as events count them.
fn now() -> f64 {
    objc2_foundation::NSProcessInfo::processInfo().systemUptime()
}

/// The screen counts from the top left; a window counts from its bottom left.
fn in_window(window: &NSWindow, at: Point) -> NSPoint {
    let height = CGDisplayBounds(CGMainDisplayID()).size.height;
    window.convertPointFromScreen(NSPoint::new(at.x, height - at.y))
}

pub fn front_app() -> Option<i32> {
    NSWorkspace::sharedWorkspace().frontmostApplication().map(|app| app.processIdentifier())
}

/// Every ordinary window on the screen, front first. No permission: only titles would need one.
pub fn windows() -> Vec<Listed> {
    let Some(list) = CGWindowListCopyWindowInfo(CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements, 0) else {
        return Vec::new();
    };
    // SAFETY: Apple documents a list of dictionaries by text, and the two kinds of list are one thing
    // to the system ("toll-free bridged"). `list` lives through the loop.
    let list: &NSArray<NSDictionary<NSString>> = unsafe { &*(&raw const *list).cast() };
    list.iter().filter_map(|window| listed(&window)).collect()
}

fn listed(window: &NSDictionary<NSString>) -> Option<Listed> {
    let number = |of: &NSDictionary<NSString>, name: &str| of.objectForKey(&NSString::from_str(name))?.downcast::<NSNumber>().ok().map(|value| value.as_f64());
    let bounds = window.objectForKey(&NSString::from_str("kCGWindowBounds"))?;
    // SAFETY: Apple documents this value as a dictionary by text.
    let bounds: Retained<NSDictionary<NSString>> = unsafe { Retained::cast_unchecked(bounds) };
    let side = |name| number(&bounds, name);
    Some(Listed {
        number: number(window, "kCGWindowNumber")? as u32,
        pid: number(window, "kCGWindowOwnerPID")? as i32,
        layer: number(window, "kCGWindowLayer")? as i64,
        at: Rect { x: side("X")?, y: side("Y")?, width: side("Width")?, height: side("Height")? },
    })
}

pub fn rect(of: CGRect) -> Rect {
    Rect { x: of.origin.x, y: of.origin.y, width: of.size.width, height: of.size.height }
}

pub fn on_main<T: Send>(work: impl FnOnce(MainThreadMarker) -> T + Send) -> T {
    run_on_main(work)
}
