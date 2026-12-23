//! check.rs: the hands on a sample window of this program: every kind of step, and the model's own try.

use std::path::Path;
use std::time::{Duration, Instant};

use channels::got::from_address;
use dispatch2::MainThreadBound;
use hands::action::Spot;
use hands::looped::work;
use hands::{Action, Body, End, Key, Point, Rules, Seen, Session, Sight, StartedBy, run};
use objc2_app_kit::{NSApplication, NSEvent, NSEventModifierFlags, NSEventType};
use objc2_foundation::{NSPoint, NSString};
use senses_mac::picture::{Whose, take};
use senses_mac::wait;
use serde_json::json;

use crate::body::{Hands, Reach, about};
use crate::events::events;
use crate::mark::{Escape, Mark};
use crate::mind::mind;
use crate::reach::{NO_PERMISSION, check_other, may_control, on_main};
use crate::sample::{Sample, Told};

/// A sample window, the hands that reach only it, and a session that may do no more.
struct Bench {
    sample: MainThreadBound<Sample>,
    hands: Hands,
    session: Session,
}

impl Bench {
    fn new(number: usize, longest: f64) -> Self {
        let (sample, window) = on_main(move |main| {
            let sample = Sample::open(main, number);
            let window = sample.window.windowNumber() as u32;
            (MainThreadBound::new(sample, main), window)
        });
        std::thread::sleep(Duration::from_millis(400));
        let pid = std::process::id() as i32;
        let session = Session::new(Rules { apps: vec![about(pid).bundle] }, StartedBy::ItsOwnWindow { pid });
        let mut hands = Hands::new(Reach::Own(window), longest);
        hands.mark = Some(Mark::new(Some(window)));
        Bench { sample, hands, session }
    }

    fn see(&mut self) -> Result<Seen, String> {
        wait(self.hands.see())
    }

    /// Looks, does one step at the pixel where that element is, and gives what came of it.
    fn step(&mut self, make: impl FnOnce(&Seen) -> Result<Action, String>) -> Result<(), String> {
        let seen = self.see()?;
        let action = make(&seen)?;
        wait(work(&mut self.hands, &self.session, &action, &seen))
    }

    fn told(&self) -> Told {
        self.sample.get_on_main(Sample::told)
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        self.sample.get_on_main(|sample| sample.window.orderOut(None));
    }
}

/// The pixel at this part of an element: (0.5, 0.5) is its middle.
fn pixel(seen: &Seen, role: &str, name: &str, across: f64, down: f64) -> Result<Spot, String> {
    let element =
        seen.elements.iter().find(|element| element.role == role && element.name == name).ok_or(format!("no {role} {name} in {:?}", seen.elements))?;
    let at = Point { x: element.at.x + element.at.width * across, y: element.at.y + element.at.height * down };
    let at = seen.frame.in_picture(at);
    Ok(Spot { x: Some(at.x), y: Some(at.y), element: None })
}

fn click(role: &'static str, name: &'static str) -> impl FnOnce(&Seen) -> Result<Action, String> {
    move |seen| Ok(Action::Click(pixel(seen, role, name, 0.5, 0.5)?))
}

fn typed(words: &str) -> impl FnOnce(&Seen) -> Result<Action, String> {
    let words = words.to_string();
    |_| Ok(Action::Type { words })
}

pub fn check(folder: &Path) -> Result<(), String> {
    let mut wrong = 0;
    let mut says = |what: &str, is_right: bool, came: String| {
        println!("{} {what}: {came}", if is_right { "ok  " } else { "FAIL" });
        wrong += !is_right as i32;
    };
    // As sharp as the display, about one pixel to a point, and shrunk: the same places each time.
    for (number, longest) in [(0, 0.0), (1, 480.0), (2, 300.0)] {
        let mut bench = Bench::new(number, longest);
        let seen = bench.see()?;
        keep(folder, &format!("sample-{number}.png"), &seen)?;
        says(
            "a look",
            seen.elements.len() >= 8,
            format!(
                "{} × {} pixels of {} × {} points, {} elements",
                seen.frame.width,
                seen.frame.height,
                seen.frame.window.width,
                seen.frame.window.height,
                seen.elements.len()
            ),
        );
        let came = bench.step(click("text field", "Name")).and_then(|()| bench.step(typed("hello é"))).and_then(|()| bench.step(click("button", "Save")));
        let told = bench.told();
        says("click, type, click", told.pressed == [("Save".to_string(), "hello é".to_string())], format!("{came:?} {:?}", told.pressed));
        let came = bench.step(|seen| Ok(Action::Drag { from: pixel(seen, "slider", "Size", 0.05, 0.5)?, to: pixel(seen, "slider", "Size", 0.75, 0.5)? }));
        let slider = bench.told().slider;
        says("drag the slider to three quarters", (slider - 75.0).abs() < 6.0, format!("{came:?} at {slider:.1}"));
        let came = bench.step(|seen| {
            Ok(Action::Scroll {
                at: Spot {
                    y: pixel(seen, "slider", "Size", 0.5, 0.5)?.y.map(|y| y + 60.0 * seen.frame.height / seen.frame.window.height),
                    ..pixel(seen, "slider", "Size", 0.3, 0.5)?
                },
                lines: 5,
            })
        });
        let scrolled = bench.told().scrolled;
        says("scroll the notes", scrolled > 0.0, format!("{came:?} by {scrolled:.0} points"));
    }
    let mut bench = Bench::new(3, 0.0);
    bench.step(click("text field", "Name"))?;
    bench.step(typed("one two"))?;
    let came = bench.step(|seen| Ok(Action::DoubleClick(pixel(seen, "text field", "Name", 0.05, 0.5)?))).and_then(|()| bench.step(typed("six")));
    says("double click takes a word, and typing replaces it", bench.told().name == "six two", format!("{came:?} {:?}", bench.told().name));
    let came = bench.step(|_| Ok(Action::Key { key: Key::SelectAll })).and_then(|()| bench.step(|_| Ok(Action::Key { key: Key::Delete })));
    says("select all, delete", bench.told().name.is_empty(), format!("{came:?} {:?}", bench.told().name));

    let came = bench.step(click("password field", "Password"));
    says("a password field is not clicked", came.as_ref().is_err_and(|why| why.contains("password")), format!("{came:?}"));
    bench.step(click("text field", "Name"))?;
    bench.step(|_| Ok(Action::Key { key: Key::Tab }))?;
    let mut came = bench.step(typed("secret"));
    // This layout may have the fields the other way round: the cursor may need to go on once more.
    if came.is_ok() {
        bench.step(|_| Ok(Action::Key { key: Key::Tab }))?;
        came = bench.step(typed("secret"));
    }
    says("nor typed into when the tab key led there", came.is_err() && bench.told().password.is_empty(), format!("{came:?}"));

    let mut bench = Bench::new(4, 0.0);
    bench.step(click("text field", "Name"))?;
    let escape = Escape::inside(bench.session.stop.clone())?;
    let press = std::thread::spawn(|| {
        std::thread::sleep(Duration::from_millis(400));
        press_escape();
        Instant::now()
    });
    let long = "abcdefghij".repeat(10);
    let came = bench.step(typed(&long));
    let ended = Instant::now();
    let pressed = press.join().map_err(|_| "the Escape press broke")?;
    drop(escape);
    let written = bench.told().name.len();
    says(
        "Escape stops it in the middle of a word",
        came == Err("stopped by the person".into()) && written < long.len(),
        format!("{written} of {} letters, {} ms after the key", long.len(), ended.saturating_duration_since(pressed).as_millis()),
    );
    // The mark that goes around another app's window, shown around the sample for its picture.
    let mark = Mark::new(None);
    mark.around(bench.see()?.frame.window);
    std::thread::sleep(Duration::from_millis(200));
    let shot = take(Whose::Own, |window| unsafe { window.windowID() } == mark.number(), 0.0)?;
    drop(mark);
    std::fs::write(folder.join("mark.png"), shot.png).map_err(|problem| problem.to_string())?;
    let panel = on_main(crate::panel::behind);
    std::thread::sleep(Duration::from_millis(400));
    let shot = take(Whose::Own, |window| unsafe { window.windowID() } == panel, 0.0)?;
    std::fs::write(folder.join("panel.png"), shot.png).map_err(|problem| problem.to_string())?;
    let everywhere = Escape::everywhere(bench.session.stop.clone()).map(drop);
    says("the Escape key can be heard everywhere", everywhere.is_ok(), format!("{everywhere:?}"));

    if may_control() {
        says("other apps", true, "macOS allows this app to control others: that part is for the person to try".into());
    } else {
        let pid = std::process::id() as i32;
        let seen = bench.see()?;
        let step = hands::Step::Type { words: "x".into() };
        let refused = check_other(&events(&step)[0], pid, 0, seen.frame.window);
        let blind = wait(Hands::new(Reach::Other(pid), 0.0).see());
        says("without the permission nothing is sent to another app", refused == Err(NO_PERMISSION.into()) && blind.is_err(), format!("{refused:?}"));
    }
    if wrong > 0 { Err(format!("{wrong} wrong")) } else { Ok(()) }
}

/// The key as this program's own queue gets it: nothing outside sees it.
fn press_escape() {
    on_main(|main| {
        let words = NSString::from_str("\u{1b}");
        let made = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
            NSEventType::KeyDown,
            NSPoint::ZERO,
            NSEventModifierFlags::empty(),
            0.0,
            0,
            None,
            &words,
            &words,
            false,
            53,
        );
        if let Some(made) = made {
            NSApplication::sharedApplication(main).postEvent_atStart(&made, true);
        }
    });
}

/// The same task on `count` windows, each laid out another way.
pub fn trial(folder: &Path, count: usize, sight: Sight, reasoning: &'static str, longest: f64) -> Result<(), String> {
    let mut right = 0;
    for number in 0..count {
        let mut bench = Bench::new(number, longest);
        bench.session.file = Some(folder.join(format!("log-{number}.jsonl")));
        let _escape = Escape::inside(bench.session.stop.clone())?;
        let first = bench.see()?;
        keep(folder, &format!("trial-{number}.png"), &first)?;
        let started = Instant::now();
        let goal = "Type hello into the Name field, then press Save. Press Save once.";
        let end = wait(run(&mut bench.hands, &mut mind(reasoning), goal, sight, &mut bench.session));
        let told = bench.told();
        let is_right = matches!(end, End::Said(_)) && told.pressed == [("Save".to_string(), "hello".to_string())];
        right += is_right as usize;
        keep(folder, &format!("trial-{number}-end.png"), &bench.see()?)?;
        println!(
            "{}",
            json!({"try": number, "right": is_right, "seconds": started.elapsed().as_secs(), "steps": bench.session.log.len(), "end": format!("{end:?}"), "pressed": told.pressed, "name": told.name, "log": bench.session.log})
        );
    }
    println!("{right} right of {count} ({sight:?}, reasoning {reasoning}, longest side {longest})");
    Ok(())
}

fn keep(folder: &Path, name: &str, seen: &Seen) -> Result<(), String> {
    let Some(picture) = &seen.picture else { return Ok(()) };
    std::fs::write(folder.join(name), from_address(picture)?).map_err(|problem| format!("{name}: {problem}"))
}
