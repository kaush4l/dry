//! Pets: what lives in the window beside the page. A pet is one Markdown
//! file (`pets/<name>/pet.md`, or one saved while the app runs), read here
//! into a `Pet`: its colours, the times of its day, and its behaviour. The
//! file says what it is like; the Rust is only the two kinds of life a file
//! can ask for:
//! - the **cat** (`cat`): a body that runs, jumps, purrs and sleeps, behind
//!   the page;
//! - a **scene** (`scene`): layers of land that go by for ever in a lane at
//!   the bottom of the window, with drawings, colours and clicks from the
//!   file.
//!
//! Pure: no GPUI and no clock. The app makes one live (`Alive`), says what it
//! sees (`see`), and paints the rectangles of its `frame`.

mod cat;
mod file;
mod hooks;
mod reacting;
mod scene;

use std::sync::Arc;

pub use hooks::{Reactions, TEMPLATES, Template};

use crate::{ColourToken, Event, Rgba};

/// The pets the app ships, each by its folder's name, with its file's text.
pub const SHIPPED_PETS: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/pets.rs"));

/// The pet shown until one is picked.
pub const DEFAULT_PET: &str = "cat";
/// Picked instead of a pet: none shows.
pub const NO_PET: &str = "none";

/// The text of the shipped pet `name`.
pub fn shipped(name: &str) -> Option<&'static str> {
    SHIPPED_PETS.iter().find(|(pet, _)| *pet == name).map(|(_, text)| *text)
}

/// Whether a new pet may be called `name`.
pub fn check_name(name: &str) -> Result<(), String> {
    match name {
        _ if !crate::ui::outline::is_name(name) => Err(format!("{name}: a name is lower-case letters, digits and dashes")),
        NO_PET => Err(format!("{name}: means no pet; another name")),
        _ if shipped(name).is_some() => Err(format!("{name}: a pet the app ships; another name")),
        _ => Ok(()),
    }
}

/// The pointer, as a pet sees it: the pet decides what it was over.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pointer {
    /// Where it is, in px from the top left of the pet's area.
    pub x: f32,
    pub y: f32,
    /// Presses so far: one more is a new click.
    pub clicks: u32,
    /// Inside the window; false once it has left.
    pub inside: bool,
}

/// What a pet reacts to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Inputs {
    /// Its area, in px; the bottom is its floor.
    pub width: f32,
    pub height: f32,
    /// The person asks for reduced motion: it holds still.
    pub still: bool,
    /// Power is being saved: it moves in fewer pictures, and left alone it
    /// rests.
    pub saving: bool,
    /// The time of day here, in hours: 13.5 is half past one.
    pub hour: f64,
    /// The pointer, once it has been seen over the window.
    pub pointer: Option<Pointer>,
    /// What the person lets it react to.
    pub reactions: Reactions,
}

impl Inputs {
    /// Whether nothing else is new since `before` but where the pointer is,
    /// and the hour: a pet on the move takes that in at its next picture.
    pub fn only_moved(self, before: Inputs) -> bool {
        let same = |pointer: Option<Pointer>| pointer.map(|pointer| (pointer.clicks, pointer.inside));
        same(self.pointer) == same(before.pointer) && Inputs { pointer: before.pointer, hour: before.hour, ..self } == before
    }
}

/// Seconds between two pictures of what moves while power is saved. A step
/// still shows as a step, and a jump as a jump.
const SAVING: f64 = 0.1;

/// One rectangle to paint, in px from the top left of the pet's area.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Draw {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// Its colour: a place in the frame's `colours`.
    pub ink: usize,
    /// Multiplies the colour's own opacity, 0 to 1.
    pub alpha: f32,
}

/// A colour as a pet's file gives it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Paint {
    /// The shown theme's: the pet wears it.
    Token(ColourToken),
    Own(Rgba),
}

/// A colour on its way from one time of day to the next: `share` of `to`
/// in `from`, 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mix {
    pub from: Paint,
    pub to: Paint,
    pub share: f32,
}

impl Mix {
    /// The colour now; `theme` gives a token's.
    pub fn colour(self, theme: impl Fn(ColourToken) -> Rgba) -> Rgba {
        let [from, to] = [self.from, self.to].map(|paint| match paint {
            Paint::Token(token) => theme(token).0,
            Paint::Own(rgba) => rgba.0,
        });
        let byte = |at: u32| {
            let [from, to] = [from, to].map(|colour| (colour >> at & 0xFF) as f32);
            ((from + (to - from) * self.share).round() as u32) << at
        };
        Rgba(byte(24) | byte(16) | byte(8) | byte(0))
    }
}

/// One picture of a pet.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    /// Back to front.
    pub draws: Vec<Draw>,
    /// What the draws' inks are now.
    pub colours: Vec<Mix>,
    /// When the picture next changes, in seconds: now, or later (a blink);
    /// `None`, not until what it sees changes.
    pub next: Option<f64>,
}

/// A time of the pet's day: from its hour until the next one's.
#[derive(Clone, Debug, PartialEq)]
struct Time {
    name: String,
    from: f64,
    /// Every colour, in the order of the pet's `colours`.
    colours: Vec<Paint>,
}

/// A pet, as its file says.
#[derive(Clone, Debug, PartialEq)]
pub struct Pet {
    /// What it is, in its file's first words.
    pub about: String,
    /// At least one, in the order of the day.
    times: Vec<Time>,
    kind: Kind,
}

#[derive(Clone, Debug, PartialEq)]
enum Kind {
    Cat(cat::Character),
    Scene(scene::Scene),
}

/// How long one time of day takes to turn into the next, in hours.
const TURN: f64 = 0.75;

impl Pet {
    /// Read a pet's file; `file` names it in what it gets wrong, a line each.
    pub fn read(file: &str, text: &str) -> Result<Pet, Vec<String>> {
        file::read(file, text)
    }

    /// How tall a lane it needs at the bottom of the window, in px; `None`
    /// when it lives behind the page and needs none.
    pub fn lane(&self) -> Option<f32> {
        match &self.kind {
            Kind::Cat(_) => None,
            Kind::Scene(scene) => Some(scene.height),
        }
    }

    /// Whether its file has a hook for anything: with none, nobody needs to
    /// tell it a thing.
    pub fn has_hooks(&self) -> bool {
        match &self.kind {
            Kind::Cat(who) => !who.hooks.0.is_empty(),
            Kind::Scene(scene) => !scene.hooks.0.is_empty(),
        }
    }

    /// Whether being told `event` could change what it does: it has a hook
    /// for it, or the event ends another's.
    pub fn heeds(&self, event: Event) -> bool {
        match &self.kind {
            Kind::Cat(who) => who.hooks.heeds(event),
            Kind::Scene(scene) => scene.hooks.heeds(event),
        }
    }

    /// How far up the page one behind it reaches while it sits, in px: the
    /// room a column leaves under its last row, so every row can be scrolled
    /// clear of it. `None` for one with a lane, which is never behind.
    pub fn stands(&self) -> Option<f32> {
        match &self.kind {
            Kind::Cat(who) => Some((who.looks.size * cat::TALL) as f32),
            Kind::Scene(_) => None,
        }
    }

    /// Which time of day it is at `hour`.
    fn time(&self, hour: f64) -> usize {
        self.times.iter().rposition(|time| time.from <= hour).unwrap_or(self.times.len() - 1)
    }

    /// The colours at `hour`, or wholly those of the time `turned` on from
    /// it.
    fn colours(&self, hour: f64, turned: usize) -> Vec<Mix> {
        let count = self.times.len();
        let now = (self.time(hour) + turned) % count;
        let since = (hour - self.times[now].from).rem_euclid(24.0);
        let share = if turned > 0 || count == 1 { 1.0 } else { (since / TURN).min(1.0) as f32 };
        let before = &self.times[(now + count - 1) % count].colours;
        before.iter().zip(&self.times[now].colours).map(|(&from, &to)| Mix { from, to, share }).collect()
    }
}

/// A pet that lives: what it was doing the last time it was told what it
/// sees.
pub struct Alive {
    pet: Arc<Pet>,
    life: Life,
}

enum Life {
    Cat(Box<cat::Cat>),
    Ride(scene::Ride),
}

impl Alive {
    /// It begins at `t` seconds, on the app's own clock.
    pub fn new(pet: Arc<Pet>, sees: Inputs, t: f64) -> Alive {
        let life = match &pet.kind {
            Kind::Cat(who) => Life::Cat(Box::new(cat::Cat::new(who.clone(), sees, t))),
            Kind::Scene(scene) => Life::Ride(scene::Ride::new(scene, sees, t)),
        };
        Alive { pet, life }
    }

    /// It lives up to `t`, and from then on sees `sees`.
    pub fn see(&mut self, sees: Inputs, t: f64) {
        match (&mut self.life, &self.pet.kind) {
            (Life::Cat(cat), _) => cat.see(sees, t),
            (Life::Ride(ride), Kind::Scene(scene)) => ride.see(scene, self.pet.time(sees.hour), self.pet.times.len(), sees, t),
            (Life::Ride(_), Kind::Cat(_)) => unreachable!("a cat does not ride"),
        }
    }

    /// Whether the pointer going to `to` could change what it does.
    pub fn minds(&self, to: Pointer) -> bool {
        match &self.life {
            Life::Cat(_) => true,
            Life::Ride(ride) => ride.minds(to),
        }
    }

    /// Told `event` at `t`: it does what its file says to that, if anything.
    pub fn hear(&mut self, event: Event, t: f64) {
        match &mut self.life {
            Life::Cat(cat) => cat.hear(event, t),
            Life::Ride(ride) => ride.hear(event, t),
        }
    }

    /// From `t` on it is `pet`: its file was changed, or another was picked.
    /// One of the same kind goes on from where it is.
    pub fn becomes(&mut self, pet: Arc<Pet>, sees: Inputs, t: f64) {
        match (&mut self.life, &pet.kind) {
            (Life::Cat(cat), Kind::Cat(who)) => cat.becomes(who.clone(), t),
            (Life::Ride(ride), Kind::Scene(scene)) => ride.becomes(scene),
            _ => *self = Alive::new(pet.clone(), sees, t),
        }
        self.pet = pet;
    }

    /// The picture at `t`, when it last saw something.
    pub fn frame(&self, t: f64) -> Frame {
        match (&self.life, &self.pet.kind) {
            (Life::Cat(cat), _) => Frame { colours: self.pet.colours(0.0, 0), ..cat.frame(t) },
            (Life::Ride(ride), Kind::Scene(scene)) => {
                let (hour, turned) = (ride.sees.hour, ride.turned);
                let time = (self.pet.time(hour) + turned) % self.pet.times.len();
                Frame { draws: ride.draws(scene, time, t), colours: self.pet.colours(hour, turned), next: Some(ride.next(t)) }
            }
            (Life::Ride(_), Kind::Cat(_)) => unreachable!("a cat does not ride"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LANE: Inputs = Inputs { width: 800.0, height: 72.0, still: false, saving: false, hour: 12.0, pointer: None, reactions: Reactions::All };

    fn shipped(name: &str) -> Arc<Pet> {
        let text = super::shipped(name).expect("it ships");
        Arc::new(Pet::read(name, text).unwrap_or_else(|problems| panic!("{}", problems.join("\n"))))
    }

    #[test]
    fn every_shipped_pet_reads_and_draws_at_every_hour() {
        assert!(SHIPPED_PETS.iter().any(|(name, _)| *name == DEFAULT_PET));
        for (name, _) in SHIPPED_PETS {
            let pet = shipped(name);
            for hour in 0..24 {
                let sees = Inputs { hour: f64::from(hour), ..LANE };
                let frame = Alive::new(pet.clone(), sees, 0.0).frame(0.0);
                assert!(!frame.draws.is_empty() && frame.draws.iter().all(|draw| draw.ink < frame.colours.len()), "{name}, {hour}:00");
            }
        }
    }

    /// At 18:00 the day's colours begin to turn, and have by 18:45.
    #[test]
    fn one_time_of_day_turns_into_the_next() {
        let pet = Pet::read("p.md", "P.\n## place\n- height: 20\n- ground: 4\n## times\n- day: 6\n- night: 18\n## colours\n- sky: #FFFFFF\n## night\n- sky: #000000\n## layers\n- sky\n  - is: fill\n  - colours: sky\n").unwrap();
        let sky = |hour: f64| pet.colours(hour, 0)[0].colour(|_| unreachable!()).to_text();
        assert_eq!([sky(17.9), sky(18.0), sky(18.375), sky(18.75), sky(3.0)], ["#FFFFFF", "#FFFFFF", "#808080", "#000000", "#000000"].map(String::from));
        // Turned on by hand, it is wholly the next time's.
        assert_eq!(pet.colours(12.0, 1)[0].colour(|_| unreachable!()).to_text(), "#000000");
    }

    /// How many pictures `name` asks for in its first minute, told `events`
    /// at 1 s, on a screen of 120 pictures a second.
    fn asked(name: &str, saving: bool, events: &[Event]) -> usize {
        let sees = Inputs { saving, height: shipped(name).lane().unwrap_or(600.0), ..LANE };
        let mut alive = Alive::new(shipped(name), sees, 0.0);
        let (mut t, mut count, mut told) = (0.0, 0, false);
        while t < 60.0 {
            alive.see(sees, t);
            if t >= 1.0 && !told {
                told = true;
                events.iter().for_each(|event| alive.hear(*event, t));
            }
            count += 1;
            let next = alive.frame(t).next.unwrap_or(f64::INFINITY);
            t = if told { next } else { next.min(1.0) }.max(t + 1.0 / 120.0);
        }
        count
    }

    /// Exact, so a change that makes a pet ask for more is seen here.
    #[test]
    fn in_low_power_a_pet_asks_for_a_few_pictures_where_it_asked_for_hundreds() {
        let counts = |name: &str, events: &[Event]| [false, true].map(|saving| asked(name, saving, events));
        for (name, pictures) in [("cat", [607, 7]), ("cloud", [114, 7]), ("domino", [802, 3]), ("midnight", [755, 3]), ("patch", [511, 7]), ("journey", [1441, 188])] {
            assert_eq!(counts(name, &[]), pictures, "{name}, left alone");
        }
        for (event, pictures) in [(Event::Thinking, [85, 11]), (Event::Waiting, [266, 62])] {
            assert_eq!(counts("cat", &[event]), pictures, "{event:?}");
        }
    }

    #[test]
    fn in_low_power_it_still_does_what_it_is_told() {
        let sees = Inputs { saving: true, height: 600.0, ..LANE };
        let mut cat = Alive::new(shipped("cat"), sees, 0.0);
        cat.see(sees, 5.0);
        let rests = cat.frame(5.0);
        assert!(rests.next.is_some_and(|next| next > 40.0), "left alone it holds still: {:?}", rests.next);
        cat.hear(Event::Waiting, 5.0);
        cat.see(sees, 5.5);
        assert_ne!(rests.draws, cat.frame(5.5).draws, "it waves");
        // And comes to the pointer.
        let mut cat = Alive::new(shipped("cat"), sees, 0.0);
        cat.see(Inputs { pointer: Some(Pointer { x: 700.0, y: 100.0, clicks: 0, inside: true }), ..sees }, 0.1);
        let left = |frame: Frame| frame.draws.iter().map(|draw| draw.x).fold(f32::MAX, f32::min);
        assert!(left(cat.frame(3.0)) > 550.0);
    }

    /// The pointer at work on the page keeps a land going, but not in low
    /// power; over the lane it does.
    #[test]
    fn in_low_power_the_land_minds_the_pointer_only_over_its_lane() {
        let at = |saving: bool, x: f32, y: f32| Inputs { saving, pointer: Some(Pointer { x, y, clicks: 0, inside: true }), ..LANE };
        let goes = |saving: bool, y: f32| {
            let mut alive = Alive::new(shipped("journey"), at(saving, 0.0, y), 0.0);
            (0..600).for_each(|step| alive.see(at(saving, step as f32, y), f64::from(step) / 10.0));
            alive.frame(60.0).next.is_some_and(|next| next < 61.0)
        };
        assert_eq!([goes(false, -200.0), goes(true, -200.0), goes(true, 20.0)], [true, false, true]);
        let mut alive = Alive::new(shipped("journey"), at(true, 0.0, -200.0), 0.0);
        let pointer = |y: f32| at(true, 9.0, y).pointer.unwrap();
        assert_eq!([alive.minds(pointer(-100.0)), alive.minds(pointer(10.0))], [false, true]);
        alive.see(at(true, 0.0, 10.0), 0.1);
        assert!(alive.minds(pointer(-100.0)), "it is told the pointer went away");
    }

    #[test]
    fn a_move_of_the_pointer_is_no_more_than_that() {
        let at = |x: f32, clicks: u32| Inputs { pointer: Some(Pointer { x, y: 5.0, clicks, inside: true }), ..LANE };
        assert!(at(9.0, 0).only_moved(at(1.0, 0)) && LANE.only_moved(LANE));
        assert!(!at(1.0, 1).only_moved(at(1.0, 0)) && !at(1.0, 0).only_moved(LANE), "a click, or its coming in");
        assert!(!Inputs { saving: true, ..LANE }.only_moved(LANE));
    }

    #[test]
    fn the_land_goes_by_for_ever_and_holds_still_when_asked() {
        let pet = shipped("journey");
        let mut alive = Alive::new(pet.clone(), LANE, 0.0);
        let first = alive.frame(0.0);
        alive.see(LANE, 0.2);
        assert_ne!(first.draws, alive.frame(0.2).draws, "it moves");
        assert!(first.next.is_some_and(|next| next > 0.0 && next < 0.1), "and asks for the next picture, not every frame");
        let mut still = Alive::new(pet, Inputs { still: true, ..LANE }, 0.0);
        let held = still.frame(0.0);
        still.see(Inputs { still: true, ..LANE }, 5.0);
        assert_eq!(held.draws, still.frame(5.0).draws);
        assert!(still.frame(5.0).next.is_some_and(|next| next > 30.0));
    }
}
