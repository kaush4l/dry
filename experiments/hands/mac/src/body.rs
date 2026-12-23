//! body.rs: eyes and hands together: the `Body` of a Mac.

use std::time::Duration;

use channels::Got;
use hands::session::Stop;
use hands::{App, Body, Frame, Seen, Soon, Step};
use objc2_app_kit::NSRunningApplication;
use senses_mac::picture::{Shot, Whose, take};

use crate::elements::window_at;
use crate::events::{Event, events};
use crate::mark::Mark;
use crate::reach::{NO_PERMISSION, check_other, front_app, may_control, on_main, rect, to_other, to_own};

/// Between two events, so the app keeps up, as with a person's fingers.
const BETWEEN: Duration = Duration::from_millis(12);
/// After a step, before the next look: the window draws what changed.
const SETTLES: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    /// A window of this program, by its number.
    Own(u32),
    /// The app of this process.
    Other(i32),
}

pub struct Hands {
    pub reach: Reach,
    /// The longest side of the picture in pixels; 0 is as sharp as the display.
    pub longest: f64,
    pub mark: Option<Mark>,
    /// The number of the window last seen.
    window: u32,
}

impl Hands {
    pub fn new(reach: Reach, longest: f64) -> Self {
        Hands { reach, longest, mark: None, window: 0 }
    }

    fn look(&mut self) -> Result<Seen, String> {
        let (shot, window, app) = match self.reach {
            Reach::Own(number) => {
                // Its elements are this program's own objects, so they are read where they live: the main thread.
                let shot = take(Whose::Own, |window| unsafe { window.windowID() } == number, self.longest)?;
                let pid = std::process::id() as i32;
                let at = rect(shot.frame);
                (shot, on_main(move |_| window_at(pid, at))?, about(pid))
            }
            Reach::Other(pid) => {
                if !may_control() {
                    return Err(NO_PERMISSION.into());
                }
                if front_app() != Some(pid) {
                    return Err(format!("{} is not in front", about(pid).name));
                }
                let is_its = |window: &objc2_screen_capture_kit::SCWindow| unsafe { window.owningApplication().is_some_and(|app| app.processID() == pid) };
                let shot = take(Whose::Anyones, is_its, self.longest)?;
                let window = window_at(pid, rect(shot.frame))?;
                (shot, window, about(pid))
            }
        };
        self.window = shot.window;
        let frame = frame(&shot);
        if let Some(mark) = &self.mark {
            mark.around(frame.window);
        }
        let picture = Got::of("image/png", shot.png).address();
        Ok(Seen { app: App { title: window.title, ..app }, frame, elements: window.elements, picture: Some(picture) })
    }

    fn send(&self, event: &Event, seen: &Seen) -> Result<(), String> {
        match self.reach {
            Reach::Own(number) => to_own(event, number),
            Reach::Other(pid) => {
                check_other(event, pid, self.window, seen.frame.window)?;
                to_other(event, pid)
            }
        }
    }
}

impl Body for Hands {
    fn see(&mut self) -> Soon<'_, Result<Seen, String>> {
        Box::pin(async { self.look() })
    }

    fn act<'a>(&'a mut self, step: &'a Step, seen: &'a Seen, stop: &'a Stop) -> Soon<'a, Result<(), String>> {
        Box::pin(async move {
            for event in events(step) {
                stop.check()?;
                self.send(&event, seen)?;
                std::thread::sleep(BETWEEN);
            }
            std::thread::sleep(SETTLES);
            Ok(())
        })
    }
}

fn frame(shot: &Shot) -> Frame {
    Frame { window: rect(shot.frame), width: shot.width as f64, height: shot.height as f64 }
}

pub fn about(pid: i32) -> App {
    let app = NSRunningApplication::runningApplicationWithProcessIdentifier(pid);
    let words = |of: Option<objc2::rc::Retained<objc2_foundation::NSString>>| of.map(|words| words.to_string()).unwrap_or_default();
    App {
        pid,
        name: words(app.as_ref().and_then(|app| app.localizedName())),
        bundle: words(app.as_ref().and_then(|app| app.bundleIdentifier())),
        title: String::new(),
    }
}
