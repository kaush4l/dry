//! picture.rs: a picture of a window or a display, through ScreenCaptureKit.
//!
//! Two doors. A program may always take its own windows: the system gives it a list of only those, and
//! asks nobody. Everything else needs the person's permission, and nothing here opens that door before
//! the system says it has been given.

use std::sync::mpsc::channel;

use block2::RcBlock;
use channels::{Ask, Got, Sense, Soon, State};
use objc2::AnyThread;
use objc2::rc::Retained;
use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep};
use objc2_core_foundation::CGRect;
use objc2_core_graphics::{CGImage, CGPreflightScreenCaptureAccess, CGRequestScreenCaptureAccess};
use objc2_foundation::{NSArray, NSDictionary, NSError};
use objc2_screen_capture_kit::{SCContentFilter, SCScreenshotManager, SCShareableContent, SCStreamConfiguration, SCWindow};

use crate::{SOON, answer, said};

const SCREEN_OFF: &str =
    "macOS has not allowed this app to take pictures of other windows (System Settings, Privacy & Security, Screen & System Audio Recording)";
/// Smaller than this is a shadow or a helper, not a window a person sees.
const A_WINDOW: f64 = 80.0;

/// A picture, and where on the screen it is: what turns a place in it into a place to press.
#[derive(Debug, Clone, PartialEq)]
pub struct Shot {
    pub png: Vec<u8>,
    /// In pixels.
    pub width: usize,
    pub height: usize,
    /// In points, from the top left of the main display.
    pub frame: CGRect,
    pub window: u32,
}

/// Whose windows to look among.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Whose {
    /// This program's own: no permission.
    Own,
    /// Anyone's: only with the permission.
    Anyones,
}

pub struct OwnWindow;
pub struct Screen;

impl Sense for OwnWindow {
    fn name(&self) -> &'static str {
        "own window"
    }

    fn state(&self) -> Soon<'_, State> {
        Box::pin(async { State::Ready })
    }

    fn run<'a>(&'a self, _: &'a Ask) -> Soon<'a, Result<Got, String>> {
        Box::pin(async { take(Whose::Own, |_| true, 0.0).map(shown) })
    }
}

impl Sense for Screen {
    fn name(&self) -> &'static str {
        "screen"
    }

    fn state(&self) -> Soon<'_, State> {
        // The system does not say whether it was refused or never asked.
        Box::pin(async { if CGPreflightScreenCaptureAccess() { State::Ready } else { State::WillAsk(SCREEN_OFF.into()) } })
    }

    fn run<'a>(&'a self, _: &'a Ask) -> Soon<'a, Result<Got, String>> {
        Box::pin(async {
            if !CGPreflightScreenCaptureAccess() {
                CGRequestScreenCaptureAccess();
                return Err(format!("{SCREEN_OFF}. Turn it on there, then open this app again."));
            }
            display().map(shown)
        })
    }
}

fn shown(shot: Shot) -> Got {
    let (width, height) = (shot.width, shot.height);
    Got::of("image/png", shot.png).with("picture", format!("{width} × {height}"))
}

/// The front window of those `is_wanted` says yes to. `longest` is the longest side of the picture in
/// pixels; 0 leaves it as sharp as the display.
pub fn take(whose: Whose, is_wanted: impl Fn(&SCWindow) -> bool, longest: f64) -> Result<Shot, String> {
    let content = content(whose)?;
    // SAFETY: plain reads of what the system just gave.
    unsafe {
        // Another app's menus and overlays lie on other layers; of this one's, all may be looked at.
        let is_window = |window: &SCWindow| {
            window.isOnScreen()
                && (whose == Whose::Own || window.windowLayer() == 0)
                && window.frame().size.width >= A_WINDOW
                && window.frame().size.height >= A_WINDOW
        };
        let window = content.windows().iter().find(|window| is_window(window) && is_wanted(window)).ok_or("there is no such window on the screen")?;
        let filter = SCContentFilter::initWithDesktopIndependentWindow(SCContentFilter::alloc(), &window);
        capture(&filter, window.frame(), window.windowID(), longest)
    }
}

/// The whole main display.
fn display() -> Result<Shot, String> {
    let content = content(Whose::Anyones)?;
    // SAFETY: as in `take`.
    unsafe {
        let display = content.displays().firstObject().ok_or("the Mac has no display on")?;
        let filter = SCContentFilter::initWithDisplay_excludingWindows(SCContentFilter::alloc(), &display, &NSArray::new());
        capture(&filter, display.frame(), 0, 0.0)
    }
}

fn content(whose: Whose) -> Result<Retained<SCShareableContent>, String> {
    if whose == Whose::Anyones && !CGPreflightScreenCaptureAccess() {
        return Err(SCREEN_OFF.into());
    }
    let (send, receive) = channel();
    let done = RcBlock::new(move |content: *mut SCShareableContent, problem: *mut NSError| {
        // SAFETY: the system gives a live object or null; retain keeps it past this call.
        let came = unsafe { Retained::retain(content).ok_or_else(|| said(problem).unwrap_or("no list of windows came".into())) };
        // Nobody listens any more once the wait is over.
        let _ = send.send(came);
    });
    // SAFETY: the block takes what these two methods document.
    unsafe {
        match whose {
            Whose::Own => SCShareableContent::getCurrentProcessShareableContentWithCompletionHandler(&done),
            Whose::Anyones => SCShareableContent::getShareableContentWithCompletionHandler(&done),
        }
    }
    answer(&receive, SOON, "the list of windows")
}

/// # Safety
/// `filter` came from the system's own list.
unsafe fn capture(filter: &SCContentFilter, frame: CGRect, window: u32, longest: f64) -> Result<Shot, String> {
    let sharp = unsafe { filter.pointPixelScale() } as f64;
    let long_side = frame.size.width.max(frame.size.height);
    let scale = if longest > 0.0 { sharp.min(longest / long_side) } else { sharp };
    let (send, receive) = channel();
    let done = RcBlock::new(move |image: *mut CGImage, problem: *mut NSError| {
        // SAFETY: a live image or null, read inside the call.
        let came = unsafe { image.as_ref().ok_or_else(|| said(problem).unwrap_or("no picture came".into())).and_then(png) };
        let _ = send.send(came);
    });
    // SAFETY: plain setters, and the block the method documents.
    unsafe {
        let how = SCStreamConfiguration::new();
        how.setWidth((frame.size.width * scale).round() as usize);
        how.setHeight((frame.size.height * scale).round() as usize);
        how.setShowsCursor(false);
        // Without it the picture has a margin for the shadow, and every place in it is a little off.
        how.setIgnoreShadowsSingleWindow(true);
        SCScreenshotManager::captureImageWithFilter_configuration_completionHandler(filter, &how, Some(&done));
    }
    let (png, width, height) = answer(&receive, SOON, "the picture")?;
    Ok(Shot { png, width, height, frame, window })
}

fn png(image: &CGImage) -> Result<(Vec<u8>, usize, usize), String> {
    let (width, height) = (CGImage::width(Some(image)), CGImage::height(Some(image)));
    let drawn = NSBitmapImageRep::initWithCGImage(NSBitmapImageRep::alloc(), image);
    // SAFETY: no properties are given, so none can be of a wrong type.
    let file = unsafe { drawn.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new()) };
    let file = file.ok_or("the picture could not be written as PNG")?;
    Ok((file.to_vec(), width, height))
}
