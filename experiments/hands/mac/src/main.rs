//! hands: see → act → see again on a Mac.
//!
//! ```text
//! hands                             the window where the person picks an app and presses Start
//! hands --check <folder>            every kind of step on a sample window of its own; no model
//! hands --trial <folder> <count> <picture|elements|both> <reasoning> <longest side>
//!                                   "press Save after typing hello", by the local model, on sample windows
//! ```
//!
//! The last two reach only windows of this program and make no question appear.

mod body;
mod check;
mod elements;
mod events;
mod mark;
mod mind;
mod panel;
mod reach;
mod sample;

use std::path::PathBuf;

use hands::Sight;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match arguments.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => panel::open(),
        ["--check", folder] => {
            let folder = PathBuf::from(folder);
            beside_the_app(move || check::check(&folder));
        }
        ["--trial", folder, count, sight, reasoning, longest] => {
            let sight = match sight {
                "picture" => Sight::Picture,
                "elements" => Sight::Elements,
                _ => Sight::Both,
            };
            let (Ok(count), Ok(longest)) = (count.parse(), longest.parse()) else { return eprintln!("the count and the longest side are numbers") };
            // It lives as long as the program: one run, one setting.
            let reasoning: &'static str = String::from(reasoning).leak();
            let folder = PathBuf::from(folder);
            beside_the_app(move || check::trial(&folder, count, sight, reasoning, longest));
        }
        _ => eprintln!("hands, hands --check <folder>, or hands --trial <folder> <count> <picture|elements|both> <reasoning> <longest side>"),
    }
}

/// Runs the work on a thread of its own while the main one keeps the windows alive, then ends.
fn beside_the_app(work: impl FnOnce() -> Result<(), String> + Send + 'static) {
    let main = MainThreadMarker::new().expect("a program starts on its main thread");
    let app = NSApplication::sharedApplication(main);
    // No place in the Dock, and never in front of what the person is doing.
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    std::thread::spawn(move || {
        let ended = work();
        if let Err(why) = &ended {
            eprintln!("{why}");
        }
        std::process::exit(ended.is_err() as i32);
    });
    app.run();
}
