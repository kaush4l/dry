//! A scene: land that goes by for ever in a lane. Its layers lie one over
//! another, back to front, each sliding at its own speed, so the far ones
//! pass slowly and the near ones fast.
//!
//! Nothing repeats and nothing is stored: where a hill rises or a tree
//! stands is worked out from how far along it is (`chance`), the same every
//! time, so the land has no end. Everything is drawn in square cells, one
//! colour each, and each run of one colour along a row is one rectangle.

use super::hooks::Hooks;
use super::reacting::Reacting;
use super::{Draw, Inputs, Pointer, SAVING};
use crate::{Event, Weight};

/// How many pictures a second: enough for the fastest layer to pass
/// smoothly cell by cell.
const PICTURES: f64 = 24.0;
/// While power is saved, it stops after this many seconds at the most.
const SAVING_RESTS: f64 = 15.0;
/// How many of its pictures a moving drawing shows a second.
const STEPS: f64 = 6.0;
/// How long a puff lives (seconds), and how fast it rises and falls behind
/// (cells a second).
const PUFF: f64 = 2.4;
const RISES: f64 = 7.0;
const TRAILS: f64 = 9.0;
/// Stopping and setting off take about this long, in seconds.
const EASE: f64 = 0.8;

/// A picture in cells: the place of each cell's colour, `None` for clear.
#[derive(Clone, Debug, PartialEq)]
pub struct Drawing {
    pub name: String,
    pub w: usize,
    pub h: usize,
    /// Its pictures, each row after row; a moving one has more than one.
    pub pictures: Vec<Vec<Option<usize>>>,
    /// Where puffs come out of it, if its file marks it (`*`).
    pub vent: Option<(usize, usize)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub name: String,
    pub is: Is,
    /// Cells a second it goes by at.
    pub speed: f64,
    /// The times of day it shows in (their places); `None`, always.
    pub only: Option<Vec<usize>>,
}

/// What a layer is.
#[derive(Clone, Debug, PartialEq)]
pub enum Is {
    /// Colours in even bands, top to bottom: over the ground line, or under
    /// it.
    Fill { inks: Vec<usize>, ground: bool },
    /// Hills or peaks, from the ground line up.
    Ridge { ink: usize, edge: Option<usize>, height: (f64, f64), long: f64, sharp: bool },
    /// Drawings standing along the way, one every so many cells.
    Row { draws: Vec<usize>, every: f64, up: (f64, f64), even: bool },
    /// Drawings side by side that stay where they are, so far across.
    Thing { draws: Vec<usize>, across: f64, up: f64, puffs: Option<(usize, f64)> },
}

/// What a click on a layer does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Does {
    /// A drawing comes out of what was clicked, and rises.
    Puff(usize),
    /// The next time of day, until it is the real one again.
    NextTime,
    /// It stops, or sets off again.
    StopOrGo,
}

/// What a hook has it do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reacts {
    /// It goes at this many times its speed.
    Pace(f64),
    /// The next time of day.
    NextTime,
    /// A drawing comes out of a layer's first, once.
    Puff { drawing: usize, layer: usize },
}

impl Reacts {
    /// Those with a name of their own. (`go`: even when it rests.)
    pub const PACES: [(&str, Reacts); 5] = [("go", Reacts::Pace(1.0)), ("stop", Reacts::Pace(0.0)), ("slow", Reacts::Pace(0.45)), ("fast", Reacts::Pace(1.4)), ("next-time", Reacts::NextTime)];

    /// How long it takes, done once, in seconds.
    fn seconds(self) -> f64 {
        match self {
            Reacts::Pace(_) => 3.0,
            Reacts::NextTime | Reacts::Puff { .. } => 0.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Scene {
    /// The lane's height and a cell's size, in px.
    pub height: f32,
    pub cell: f32,
    /// How many cells lie under the ground line.
    pub ground: i64,
    pub drawings: Vec<Drawing>,
    pub layers: Vec<Layer>,
    /// The layer clicked, and what that does.
    pub clicks: Vec<(usize, Does)>,
    /// What it does when something happens in the app.
    pub hooks: Hooks<Reacts>,
    /// With the pointer still this many seconds, it stops and waits.
    pub rests_after: f64,
}

/// Where a drawing stands now: its layer, its top left cell, and which.
struct Stands {
    layer: usize,
    x: i64,
    y: i64,
    drawing: usize,
}

/// Chance that is the same every time: 0 to 1 for the `n`th of `kind`.
fn chance(n: i64, kind: u64) -> f64 {
    let mut x = (n as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ kind.wrapping_mul(0xD1B5_4A32_D192_ED03);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((x ^ (x >> 31)) >> 11) as f64 / (1u64 << 53) as f64
}

/// How high the ridge is at `x`, 0 to 1: three waves whose lengths never
/// meet, so it never repeats.
fn ridge(x: f64, long: f64, sharp: bool, kind: u64) -> f64 {
    let wave = |length: f64, n: i64| {
        let at = (x / length + chance(n, kind)).rem_euclid(1.0);
        if sharp { (at * 2.0 - 1.0).abs() } else { 0.5 + 0.5 * (at * std::f64::consts::TAU).sin() }
    };
    wave(long, 1) * 0.58 + wave(long * 0.381_966, 2) * 0.3 + wave(long * 0.134_7, 3) * 0.12
}

impl Scene {
    /// The lane in cells: across, and down.
    fn cells(&self, sees: &Inputs) -> (i64, i64) {
        ((sees.width / self.cell).ceil() as i64, (self.height / self.cell).round() as i64)
    }

    /// Where every drawing of layer `at` stands, `gone` seconds along.
    fn standing(&self, at: usize, (cols, rows): (i64, i64), gone: f64) -> Vec<Stands> {
        let layer = &self.layers[at];
        let floor = rows - self.ground;
        let kind = at as u64 + 1;
        match &layer.is {
            Is::Row { draws, every, up, even } => {
                let past = (gone * layer.speed).floor() as i64;
                // One more on the left: what stands there may reach in.
                let widest = draws.iter().map(|&drawing| self.drawings[drawing].w as f64).fold(0.0, f64::max);
                let (first, last) = (((past as f64 - widest) / every).floor() as i64 - 1, ((past + cols) as f64 / every).ceil() as i64);
                let stands = |n: i64| {
                    let drawing = draws[(chance(n, kind) * draws.len() as f64) as usize];
                    let aside = if *even { 0.0 } else { chance(n, kind + 100) * 0.8 };
                    let up = up.0 + (up.1 - up.0) * chance(n, kind + 200);
                    let x = ((n as f64 + aside) * every).round() as i64 - past;
                    Stands { layer: at, x, y: floor - up.round() as i64 - self.drawings[drawing].h as i64, drawing }
                };
                (first..=last).map(stands).collect()
            }
            Is::Thing { draws, across, up, .. } => {
                let wide: i64 = draws.iter().map(|&drawing| self.drawings[drawing].w as i64).sum();
                let mut x = ((cols - wide) as f64 * across / 100.0).round() as i64;
                let stands = |&drawing: &usize| {
                    let here = Stands { layer: at, x, y: floor - up.round() as i64 - self.drawings[drawing].h as i64, drawing };
                    x += self.drawings[drawing].w as i64;
                    here
                };
                draws.iter().map(stands).collect()
            }
            _ => Vec::new(),
        }
    }
}

/// The lane's cells, each with the place of its colour.
struct Grid {
    cols: i64,
    rows: i64,
    cells: Vec<Option<usize>>,
}

impl Grid {
    fn put(&mut self, x: i64, y: i64, ink: usize) {
        if (0..self.cols).contains(&x) && (0..self.rows).contains(&y) {
            self.cells[(y * self.cols + x) as usize] = Some(ink);
        }
    }

    fn draw(&mut self, drawing: &Drawing, picture: usize, x: i64, y: i64) {
        for (at, ink) in drawing.pictures[picture % drawing.pictures.len()].iter().enumerate() {
            if let Some(ink) = ink {
                self.put(x + (at % drawing.w) as i64, y + (at / drawing.w) as i64, *ink);
            }
        }
    }
}

/// Something that came out of a drawing: which, where (cells), and when.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Puff {
    drawing: usize,
    x: f64,
    y: f64,
    born: f64,
}

/// A scene under way.
#[derive(Clone, Debug, PartialEq)]
pub struct Ride {
    pub sees: Inputs,
    /// Seconds gone along the way, and the clock when they were counted.
    gone: f64,
    at: f64,
    /// 1 at full speed, 0 stopped.
    pace: f64,
    /// On its way, or setting off.
    goes: bool,
    /// Stopped by a click.
    stopped: bool,
    /// When the pointer last did anything.
    heard: f64,
    /// How many times of day a click has turned it on.
    pub turned: usize,
    puffs: Vec<Puff>,
    /// What it was told, and the last of it that it did (when that began).
    react: Reacting<Reacts>,
    did: Option<f64>,
}

impl Ride {
    pub fn new(scene: &Scene, sees: Inputs, t: f64) -> Ride {
        Ride { react: Reacting::new(scene.hooks.clone()), did: None, sees, gone: 0.0, at: t, pace: if sees.still { 0.0 } else { 1.0 }, goes: !sees.still, stopped: false, heard: t, turned: 0, puffs: Vec::new() }
    }

    /// Told `event` at `t`. What matters sets it off from its rest too.
    pub fn hear(&mut self, event: Event, t: f64) {
        if !self.sees.reactions.hears(event) {
            return;
        }
        let was = self.react.clone();
        self.react.hear(event, t, Reacts::seconds);
        if event.weight() == Weight::Much && was != self.react {
            self.heard = t;
        }
    }

    /// Its file was changed: it goes on along the new one.
    pub fn becomes(&mut self, scene: &Scene) {
        self.react = Reacting::new(scene.hooks.clone());
        (self.puffs, self.turned, self.did) = (Vec::new(), 0, None);
    }

    /// Do what it was told, once for each: `cells` across and down.
    fn react(&mut self, scene: &Scene, times: usize, cells: (i64, i64), t: f64) -> Option<f64> {
        self.react.advance(t, Reacts::seconds);
        let showing = self.react.showing()?;
        let is_new = self.did != Some(showing.since);
        self.did = Some(showing.since);
        match showing.does {
            Reacts::Pace(pace) => return Some(pace),
            Reacts::NextTime if is_new => self.turned = (self.turned + 1) % times,
            Reacts::Puff { drawing, layer } if is_new && !self.sees.still => {
                let all = scene.standing(layer, cells, self.gone);
                // From where the smoke comes out, else from the first in sight.
                let vent = all.iter().find(|one| scene.drawings[one.drawing].vent.is_some());
                let first = || all.iter().find(|one| one.x > cells.0 / 4 && one.x < cells.0 * 3 / 4);
                if let Some(here) = vent.or_else(first).or(all.first()) {
                    self.puff(scene, drawing, here, t);
                }
            }
            _ => {}
        }
        None
    }

    /// Whether the pointer going to `to` is anything to it: while power is
    /// saved, only over the lane, or leaving it.
    pub fn minds(&self, to: Pointer) -> bool {
        let is_near = |pointer: Pointer| is_near(pointer, self.sees.height);
        !self.sees.saving || is_near(to) || self.sees.pointer.is_some_and(is_near)
    }

    /// Go on to `t`, then see `new`. `time` is the time of day's place, of
    /// `times`.
    pub fn see(&mut self, scene: &Scene, time: usize, times: usize, new: Inputs, t: f64) {
        // After a long gap (a hidden window) it goes on from where it was.
        let dt = (t - self.at).clamp(0.0, 0.25);
        self.at = t;
        let old = std::mem::replace(&mut self.sees, new);
        if new.reactions != old.reactions {
            self.react = Reacting::new(scene.hooks.clone());
        }
        let is_near = |sees: &Inputs| sees.pointer.is_some_and(|pointer| is_near(pointer, sees.height));
        // While power is saved, the pointer at work on the page above does
        // not keep it going.
        if new.pointer != old.pointer && (!new.saving || is_near(&new)) {
            self.heard = t;
        }
        if is_near(&new) != is_near(&old) {
            self.hear(if is_near(&new) { Event::PointerNear } else { Event::PointerAway }, t);
        }
        // A click first: it may stop it, or set it off.
        let clicks = |sees: &Inputs| sees.pointer.map_or(0, |pointer| pointer.clicks);
        if let Some(pointer) = new.pointer.filter(|_| clicks(&new) != clicks(&old)) {
            let (x, y) = ((pointer.x / scene.cell).floor() as i64, (pointer.y / scene.cell).floor() as i64);
            self.click(scene, (time + self.turned) % times, times, (x, y), t);
            if is_near(&new) {
                self.hear(Event::Pressed, t);
            }
        }

        let pace = self.react(scene, times, scene.cells(&new), t);
        let rests_after = if new.saving { scene.rests_after.min(SAVING_RESTS) } else { scene.rests_after };
        // `go` sets off one at rest; the other paces change one under way.
        let goes = !new.still && !self.stopped && (t - self.heard < rests_after || pace == Some(1.0));
        let wanted = if goes { pace.unwrap_or(1.0) } else { 0.0 };
        self.goes = wanted > 0.0;
        self.pace += (wanted - self.pace) * (1.0 - (-dt / EASE).exp());
        if new.still || (wanted - self.pace).abs() < 0.02 {
            self.pace = wanted;
        }
        let before = self.gone;
        self.gone += dt * self.pace;

        self.puffs.retain(|puff| t - puff.born < PUFF);
        let cells = scene.cells(&new);
        for (at, layer) in scene.layers.iter().enumerate() {
            if let Is::Thing { puffs: Some((drawing, every)), .. } = layer.is
                && shows(layer, (time + self.turned) % times)
                && (before / every).floor() != (self.gone / every).floor()
            {
                let out = scene.standing(at, cells, self.gone).into_iter().filter(|here| scene.drawings[here.drawing].vent.is_some()).collect::<Vec<_>>();
                out.iter().for_each(|here| self.puff(scene, drawing, here, t));
            }
        }
    }

    /// The cell clicked: the frontmost drawing there that a click does
    /// something to.
    fn click(&mut self, scene: &Scene, time: usize, times: usize, (x, y): (i64, i64), t: f64) {
        let cells = scene.cells(&self.sees);
        let over = |here: &Stands| {
            let drawing = &scene.drawings[here.drawing];
            (here.x..here.x + drawing.w as i64).contains(&x) && (here.y..here.y + drawing.h as i64).contains(&y)
        };
        let clicked = scene.clicks.iter().filter(|(layer, _)| shows(&scene.layers[*layer], time));
        let clicked = clicked.filter_map(|&(layer, does)| Some((scene.standing(layer, cells, self.gone).into_iter().find(over)?, does)));
        let Some((here, does)) = clicked.max_by_key(|(here, _)| here.layer) else { return };
        match does {
            Does::NextTime => self.turned = (self.turned + 1) % times,
            Does::StopOrGo => self.stopped = !self.stopped,
            Does::Puff(_) if self.sees.still => {}
            Does::Puff(drawing) => {
                // Coupled drawings are one thing: it comes out where the
                // vent is, whichever of them was clicked.
                let all = scene.standing(here.layer, cells, self.gone);
                let vent = all.iter().find(|one| matches!(scene.layers[here.layer].is, Is::Thing { .. }) && scene.drawings[one.drawing].vent.is_some());
                self.puff(scene, drawing, vent.unwrap_or(&here), t);
            }
        }
    }

    fn puff(&mut self, scene: &Scene, drawing: usize, here: &Stands, t: f64) {
        let (from, puff) = (&scene.drawings[here.drawing], &scene.drawings[drawing]);
        let (x, y) = from.vent.unwrap_or((from.w / 2, 0));
        self.puffs.push(Puff { drawing, x: here.x as f64 + x as f64 - puff.w as f64 / 2.0, y: (here.y + y as i64) as f64 - puff.h as f64 / 2.0, born: t });
    }

    /// When the picture next changes: soon while anything moves, else in a
    /// minute, for the time of day.
    pub fn next(&self, t: f64) -> f64 {
        let moves = self.goes || self.pace > 0.0 || !self.puffs.is_empty();
        let soon = if self.sees.saving { SAVING } else { 1.0 / PICTURES };
        let next = t + if moves { soon } else { 60.0 };
        // (Due already: at the next picture.)
        self.react.due().map_or(next, |due| next.min(due.max(t + soon)))
    }

    /// The lane at `t`, in the time of day `time`.
    pub fn draws(&self, scene: &Scene, time: usize, t: f64) -> Vec<Draw> {
        let (cols, rows) = scene.cells(&self.sees);
        let floor = rows - scene.ground;
        let mut grid = Grid { cols, rows, cells: vec![None; (cols * rows).max(0) as usize] };
        let picture = (self.gone * STEPS) as usize;
        for (at, layer) in scene.layers.iter().enumerate().filter(|(_, layer)| shows(layer, time)) {
            match &layer.is {
                Is::Fill { inks, ground } => {
                    let (top, bottom) = if *ground { (floor, rows) } else { (0, floor) };
                    for y in top..bottom {
                        let ink = inks[((y - top) as usize * inks.len()) / (bottom - top) as usize];
                        (0..cols).for_each(|x| grid.put(x, y, ink));
                    }
                }
                Is::Ridge { ink, edge, height, long, sharp } => {
                    let past = (self.gone * layer.speed).floor();
                    let high = |x: i64| (height.0 + (height.1 - height.0) * ridge(x as f64 + past, *long, *sharp, at as u64 + 1)).round() as i64;
                    for x in 0..cols {
                        let top = floor - high(x);
                        (top..floor).for_each(|y| grid.put(x, y, *ink));
                        if let Some(edge) = edge {
                            grid.put(x, top, *edge);
                        }
                    }
                }
                Is::Row { .. } | Is::Thing { .. } => {
                    for here in scene.standing(at, (cols, rows), self.gone) {
                        grid.draw(&scene.drawings[here.drawing], picture, here.x, here.y);
                    }
                }
            }
        }
        for puff in &self.puffs {
            // A puff's pictures are its life, from first to last.
            let (age, drawing) = (t - puff.born, &scene.drawings[puff.drawing]);
            let picture = ((age / PUFF * drawing.pictures.len() as f64) as usize).min(drawing.pictures.len() - 1);
            let (x, y) = (puff.x - age * TRAILS * self.pace, puff.y - age * RISES);
            grid.draw(drawing, picture, x.round() as i64, y.round() as i64);
        }
        self.runs(scene, &grid)
    }

    fn runs(&self, scene: &Scene, grid: &Grid) -> Vec<Draw> {
        let mut draws = Vec::new();
        for (y, row) in grid.cells.chunks(grid.cols.max(1) as usize).enumerate() {
            let mut start = 0;
            for run in row.chunk_by(|a, b| a == b) {
                if let Some(ink) = run[0] {
                    let x = start as f32 * scene.cell;
                    let w = (run.len() as f32 * scene.cell).min(self.sees.width - x);
                    draws.push(Draw { x, y: y as f32 * scene.cell, w, h: scene.cell, ink, alpha: 1.0 });
                }
                start += run.len();
            }
        }
        draws
    }
}

/// Whether the pointer is over a lane this tall.
fn is_near(pointer: Pointer, height: f32) -> bool {
    pointer.inside && (0.0..=height).contains(&pointer.y)
}

/// Whether `layer` shows in the time of day `time`.
fn shows(layer: &Layer, time: usize) -> bool {
    layer.only.as_ref().is_none_or(|only| only.contains(&time))
}

#[cfg(test)]
mod tests {
    use super::super::{Alive, Pet, Reactions};
    use super::*;
    use std::sync::Arc;

    /// 40 by 10 cells of 2 px, the ground line 2 up: a sun at the right, a
    /// train at the left that smokes, a tree every 10.
    const SMALL: &str = "Small.\n## place\n- height: 20\n- cell: 2\n- ground: 2\n## times\n- day: 6\n- night: 18\n## colours\n- sky: #FFFFFF\n- red: #FF0000\n- gold: #FFFF00\n- grey: #888888\n## pens\n- r: red\n- g: gold\n- c: grey\n## layers\n- sky\n  - is: fill\n  - colours: sky\n- sun\n  - is: thing\n  - draws: sun\n  - across: 100\n  - up: 5\n- trees\n  - is: row\n  - draws: tree\n  - every: 10\n  - even: yes\n  - speed: 5\n- train\n  - is: thing\n  - draws: car, engine\n  - puffs: smoke\n  - every: 1\n## behaviour\n- rests-after: 60\n- click\n  - sun: next-time\n  - train: smoke\n## drawings\n### sun\n```\ngg\n```\n### tree\n```\ng\n```\n### car\n```\nrrr\n```\n### engine\n```\n.*\nrr\n```\n### smoke\n```\nc\n```\n";

    const SEES: Inputs = Inputs { width: 80.0, height: 20.0, still: false, saving: false, hour: 12.0, pointer: None, reactions: Reactions::All };

    fn alive() -> Alive {
        Alive::new(Arc::new(Pet::read("small.md", SMALL).unwrap_or_else(|problems| panic!("{}", problems.join("\n")))), SEES, 0.0)
    }
    fn click(x: f32, y: f32, clicks: u32) -> Inputs {
        Inputs { pointer: Some(Pointer { x, y, clicks, inside: true }), ..SEES }
    }
    /// The px across of every run in `ink`, on the row `y` px down.
    fn at(alive: &Alive, t: f64, ink: usize, y: f32) -> Vec<f32> {
        alive.frame(t).draws.iter().filter(|draw| draw.ink == ink && draw.y == y).map(|draw| draw.x).collect()
    }

    #[test]
    fn things_stay_and_rows_go_by() {
        let mut alive = alive();
        // The sun ends at the right edge, 5 cells over the ground line.
        assert_eq!(at(&alive, 0.0, 2, 4.0), [76.0]);
        // Coach and engine, coupled: one run of five.
        assert_eq!(at(&alive, 0.0, 1, 14.0), [0.0]);
        let trees = at(&alive, 0.0, 2, 14.0);
        assert_eq!(trees, [20.0, 40.0, 60.0]);
        for step in 1..=5 {
            alive.see(SEES, f64::from(step) * 0.2);
        }
        // A second at 5 cells a second, 2 px each.
        assert_eq!(at(&alive, 1.0, 2, 14.0), [10.0, 30.0, 50.0, 70.0]);
        assert_eq!(at(&alive, 1.0, 2, 4.0), [76.0]);
        assert_eq!(alive.frame(1.0).draws.iter().filter(|draw| draw.ink == 3).count(), 1, "a puff a second");
    }

    #[test]
    fn a_click_does_what_the_file_says_and_only_there() {
        let mut alive = alive();
        alive.see(click(30.0, 8.0, 1), 0.1);
        assert_eq!(alive.frame(0.1).colours, self::alive().frame(0.0).colours, "the sky does nothing");
        // The coach: it puffs from the engine's vent.
        alive.see(click(1.0, 15.0, 2), 0.2);
        assert_eq!(alive.frame(0.2).draws.iter().filter(|draw| draw.ink == 3).count(), 1);
        // The sun: night, and again, the real time.
        let turned = |alive: &Alive| match &alive.life {
            super::super::Life::Ride(ride) => ride.turned,
            _ => unreachable!(),
        };
        alive.see(click(77.0, 5.0, 3), 0.3);
        assert_eq!(turned(&alive), 1);
        alive.see(click(77.0, 5.0, 4), 0.4);
        assert_eq!(turned(&alive), 0);
    }

    #[test]
    fn left_alone_it_stops_and_a_move_sets_it_off() {
        let mut alive = alive();
        (0..700).for_each(|n| alive.see(SEES, f64::from(n) / 10.0));
        assert!(alive.frame(69.9).next.unwrap() > 100.0, "waiting: a picture a minute");
        alive.see(click(30.0, 8.0, 0), 70.0);
        alive.see(click(30.0, 8.0, 0), 70.1);
        assert!(alive.frame(70.1).next.unwrap() < 70.2, "off again");
    }

    /// A stopped scene waits a minute for its next picture, so the click
    /// that sets it off must ask for one at once.
    #[test]
    fn a_click_stops_it_and_another_sets_it_off() {
        let text = SMALL.replace("- sun: next-time", "- sun: stop-or-go");
        let mut alive = Alive::new(Arc::new(Pet::read("small.md", &text).unwrap()), SEES, 0.0);
        (0..100).for_each(|n| alive.see(click(77.0, 5.0, 1), 0.1 + f64::from(n) / 10.0));
        assert!(alive.frame(10.0).next.unwrap() > 60.0, "stopped");
        alive.see(click(77.0, 5.0, 2), 30.0);
        assert!(alive.frame(30.0).next.unwrap() < 30.1, "off again");
    }

    #[test]
    fn the_land_does_not_repeat() {
        let hills: Vec<i64> = (0..4000).map(|x| (ridge(f64::from(x), 60.0, false, 1) * 30.0).round() as i64).collect();
        assert!(hills.iter().all(|high| (0..=30).contains(high)));
        assert!((1..=3000).all(|on| hills[..400] != hills[on..on + 400]));
    }

    #[test]
    fn its_hooks_stop_it_and_send_up_smoke() {
        let text = SMALL.replace("## drawings", "## hooks\n- take: playful\n- item-done: smoke from train\n- phase-done: next-time\n\n## drawings");
        let mut alive = Alive::new(Arc::new(Pet::read("small", &text).unwrap()), SEES, 0.0);
        // Live from one time to another, told those first; what it is then.
        let mut live = |from: f64, to: f64, told: &[Event]| {
            told.iter().for_each(|event| alive.hear(*event, from));
            let steps = ((to - from) * 24.0) as u32;
            (0..steps).for_each(|step| alive.see(SEES, from + f64::from(step) / 24.0));
            let crate::pet::Life::Ride(ride) = &alive.life else { panic!("a scene") };
            (ride.clone(), alive.frame(to).next.unwrap() - to)
        };
        let (before, _) = live(0.0, 5.0, &[]);
        let (waits, next) = live(5.0, 15.0, &[Event::Waiting]);
        assert_eq!(waits.pace, 0.0);
        assert!(next > 30.0, "stopped, it asks for no pictures: {next}");
        let (goes, _) = live(15.0, 20.0, &[Event::Replied]);
        assert!(goes.pace > 0.99 && goes.gone > before.gone);
        let (turned, _) = live(20.0, 21.0, &[Event::PhaseDone]);
        assert_eq!(turned.turned, 1, "once, not at every picture");
    }
}
