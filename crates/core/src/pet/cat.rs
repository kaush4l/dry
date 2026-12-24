//! The cats. One body and one way to move, in px, from dry's first cat;
//! everything that makes a cat this cat is in its file: its coat, build,
//! ears, tail and eyes (`Looks`), and its ways (`Habits`). Each part is
//! drawn twice, first fattened in the outline colour and then filled, so
//! the whole cat gets one sticker outline.
//!
//! What it does: it runs under the pointer (speed by distance, eased); a
//! pointer just above its head (up to 340 px over the floor) makes it
//! crouch and jump for it; too high and it misses, more excited with every
//! miss (higher jumps, up to a limit; three tries a spot), and after the
//! last it sulks. A pointer held still in reach 2.6 s is stalked, then
//! pounced on and caught (a burst of hearts). A click on it purrs hearts,
//! or makes it huff, as its file says. Left to itself it does what its file
//! lists (washes, yawns, stretches, loafs, looks about), then falls asleep;
//! any move wakes it. The pointer leaving through a side sends it to that
//! edge. `still` (reduced motion): it sits and only turns its head.
//! `saving` (low power): all it does for the person it does, in ten pictures
//! a second; left alone it holds still until it falls asleep.
//!
//! Its face says how it is: pupils go from slits to round as it gets
//! excited and follow the pointer, the lids come down and slant, the ears
//! fold, the mouth opens, the cheeks colour. All of it is one `Pose`, each
//! value easing to what the moment wants (`Sim::wants`).
//!
//! Time: it steps on a fixed 120 Hz tick, so it moves the same at any frame
//! rate. Sitting still it stops ticking; a timer (2.5-6.5 s) wakes it for a
//! blink, a tail swish or one of its habits, and asleep it wants no frame
//! until something changes (`Frame::next`). Chance is seeded, so it is
//! repeatable.
//!
//! Pure: no GPUI and no clock. The app says what the cat sees (`see`) and
//! paints the rectangles of `frame`: the paths (ellipses, round strokes,
//! the ear triangles, the hearts) are filled into a grid of 1 px, and each
//! run of one ink along a row is one rectangle.

use std::f64::consts::PI;

use super::hooks::{Hooks, Reactions};
use super::reacting::{Reacting, Showing};
use super::{Draw, Frame, Inputs, Pointer, SAVING};
use crate::{Event, Weight};

/// What a cat is drawn in, by the names its file gives the colours, and the
/// one used when the file leaves a name out; none, it has to say.
pub const INKS: [(&str, Option<&str>); 12] = [
    ("fur", None),
    ("outline", None),
    ("far", None),
    ("heart", None),
    ("mark", Some("far")),
    ("spot", Some("mark")),
    ("pale", Some("fur")),
    ("eye", Some("fur")),
    ("nose", Some("heart")),
    ("wear", Some("heart")),
    ("light", Some("pale")),
    ("pupil", Some("outline")),
];

/// How tall one of size 1 is, sitting, to the tips of its ears, in px.
pub const TALL: f64 = 66.0;

/// One of `INKS`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ink {
    Fur,
    /// The outline round every part, the mouth and closed eyes.
    Outline,
    /// The far legs and ear, the tail, the whiskers.
    Far,
    /// The hearts and its cheeks.
    Heart,
    /// Stripes, patches or points, as its coat goes.
    Mark,
    /// A second colour of patch.
    Spot,
    /// The muzzle, chest and paws.
    Pale,
    /// The eyes, and the `z z`.
    Eye,
    /// The nose, the tongue and the inside of the ears.
    Nose,
    /// What it wears.
    Wear,
    /// The light in its eyes, and the bell.
    Light,
    Pupil,
}

/// A choice a file makes by one of a few words.
macro_rules! choice {
    ($(#[$about:meta])* $name:ident { $($(#[$one:meta])* $word:literal => $value:ident),+ $(,)? }) => {
        $(#[$about])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
        pub enum $name { #[default] $($(#[$one])* $value),+ }
        impl $name {
            pub const ALL: &[(&str, $name)] = &[$(($word, $name::$value)),+];
        }
    };
}

choice! {
    /// How its coat is marked.
    Coat { "plain" => Plain, "tabby" => Tabby, "patches" => Patches, "points" => Points, "tuxedo" => Tuxedo }
}
choice! {
    Build { "slim" => Slim, "round" => Round, "fluffy" => Fluffy }
}
choice! {
    Ears { "up" => Up, "folded" => Folded, "tufted" => Tufted }
}
choice! {
    Tail { "long" => Long, "plume" => Plume, "bob" => Bob }
}
choice! {
    /// How its eyes are when nothing is going on.
    Eyes { "round" => Round, "sleepy" => Sleepy, "sharp" => Sharp }
}
choice! {
    Wears { "nothing" => Nothing, "collar" => Collar, "scarf" => Scarf, "bow" => Bow }
}
choice! {
    /// What a click on it gets: hearts, a huff, or two huffs and then hearts.
    Clicked { "purrs" => Purrs, "huffs" => Huffs, "huffs-first" => HuffsFirst }
}
choice! {
    /// What it does when left to itself, and what its hooks may name.
    Act {
        "wash" => Wash,
        "yawn" => Yawn,
        "stretch" => Stretch,
        /// Lies with its paws tucked in, until something else comes up.
        "loaf" => Loaf,
        "look" => Look,
        /// After the last jump that missed; a file may ask for it too.
        "sulk" => Sulk,
        /// Thinks along: its nose up, and three dots over it.
        "look-up" => LookUp,
        /// Sits up and looks out at the person.
        "look-at-you" => LookAtYou,
        /// Looks at the person and beckons, now and then.
        "wave" => Wave,
        /// Its head to one side: what is this?
        "tilt" => Tilt,
        /// Treads with its front paws, as cats do on a blanket.
        "knead" => Knead,
        /// Two hops on the spot, eyes shut for joy.
        "hop" => Hop,
        /// Worried: low, its ears back.
        "ears-down" => EarsDown,
        /// Hearts.
        "purr" => Purr,
    }
}

impl Act {
    /// Where its nose points meanwhile: down is more, up less; to one side
    /// when its face is to the person. `None`, where the pointer is.
    fn nose(self) -> Option<f64> {
        match self {
            Act::LookUp => Some(-0.42),
            Act::LookAtYou | Act::Hop | Act::Purr => Some(0.0),
            Act::Wave => Some(-0.08),
            Act::Tilt => Some(0.3),
            Act::Knead => Some(0.2),
            Act::EarsDown => Some(0.12),
            _ => None,
        }
    }

    /// How long it takes, in ms.
    fn lasts(self) -> f64 {
        match self {
            Act::Wash => 3400.0,
            Act::Yawn => 1500.0,
            Act::Stretch => 2000.0,
            Act::Loaf => f64::INFINITY,
            Act::Look => 2600.0,
            Act::Sulk | Act::LookUp | Act::LookAtYou | Act::Tilt | Act::EarsDown => 2200.0,
            Act::Wave => 1600.0,
            Act::Knead => 2400.0,
            Act::Hop => HOP_MS,
            Act::Purr => 1500.0,
        }
    }

    /// How long a hook does it once, in seconds.
    fn seconds(self) -> f64 {
        self.lasts().min(4000.0) / 1e3
    }

    /// A pose it takes and keeps: once in it, nothing moves, and no
    /// picture is asked for.
    fn is_still(self) -> bool {
        matches!(self, Act::Loaf | Act::Sulk | Act::LookUp | Act::LookAtYou | Act::Tilt | Act::EarsDown)
    }

    /// What is over its head meanwhile, `#` one px.
    fn mark(self) -> Option<&'static [&'static str]> {
        match self {
            Act::LookUp => Some(&DOTS),
            Act::Tilt => Some(&ASKS),
            Act::Wave => Some(&CALLS),
            _ => None,
        }
    }
}

/// Held by a hook, one that moves is done again: this many times its own
/// length later, then twice as long after that, and so on. A paw that never
/// stops is a paw nobody sees, and every picture of it costs.
const BOUTS: f64 = 8.0;

/// Two hops: down, up and down, and a smaller one.
const HOP_MS: f64 = 1000.0;

/// How high it is and how flat (`sq`), `since` ms into its two hops. Down
/// before it goes up, long as it leaves, flat as it lands.
fn hop(since: f64) -> (f64, f64) {
    let arc = |from: f64, long: f64, high: f64| {
        let p = (since - from) / long;
        (high * 4.0 * p * (1.0 - p), -0.7 * (1.0 - 2.0 * p).abs())
    };
    match since {
        since if since < 140.0 => (0.0, (since / 140.0 * PI / 2.0).sin()),
        since if since < 480.0 => arc(140.0, 340.0, 26.0),
        since if since < 580.0 => (0.0, 1.0),
        since if since < 800.0 => arc(580.0, 220.0, 10.0),
        since if since < 880.0 => (0.0, 0.7),
        _ => (0.0, 0.0),
    }
}

/// How it looks (`## looks` in its file).
#[derive(Clone, Debug, PartialEq)]
pub struct Looks {
    /// 1 is about 62 px tall.
    pub size: f64,
    pub coat: Coat,
    pub build: Build,
    pub ears: Ears,
    pub tail: Tail,
    pub eyes: Eyes,
    pub wears: Wears,
}

impl Default for Looks {
    fn default() -> Looks {
        Looks { size: 1.0, coat: Coat::Plain, build: Build::Slim, ears: Ears::Up, tail: Tail::Long, eyes: Eyes::Round, wears: Wears::Nothing }
    }
}

/// What its file says of its ways (`## behaviour`).
#[derive(Clone, Debug, PartialEq)]
pub struct Habits {
    /// How fast it runs, at most, in px a second.
    pub speed: f64,
    /// How high it jumps when calm, in px; it goes higher with every miss.
    pub reach: f64,
    /// Alone this many seconds, it falls asleep.
    pub naps_after: f64,
    /// It gets up only when the pointer is this many px away.
    pub stays_put: f64,
    pub clicked: Clicked,
    pub acts: Vec<Act>,
}

impl Default for Habits {
    fn default() -> Habits {
        Habits { speed: 480.0, reach: 70.0, naps_after: 20.0, stays_put: 16.0, clicked: Clicked::Purrs, acts: Vec::new() }
    }
}

/// Which cat it is, all its file says but the colours.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Character {
    pub looks: Looks,
    pub habits: Habits,
    pub hooks: Hooks<Act>,
}

/// What its face and body are doing, each from 0 to 1 unless said.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Pose {
    /// Its pupils: slits, to round.
    pupil: f64,
    /// Its lids: open, to shut.
    lid: f64,
    /// Its lids slanted: 1 cross, -1 sorry.
    slant: f64,
    mouth: f64,
    /// Its cheeks' colour.
    blush: f64,
    /// Its face turned away: -1 back, 1 further forward.
    turn: f64,
    /// Bowed down in a stretch.
    bow: f64,
    /// A paw up to its face.
    paw: f64,
    /// Its face to the person: straight out of the picture.
    front: f64,
    /// A paw up beside its head, beckoning.
    wave: f64,
    /// Its front paws treading.
    knead: f64,
}

impl Pose {
    fn values(self) -> [f64; 11] {
        [self.pupil, self.lid, self.slant, self.mouth, self.blush, self.turn, self.bow, self.paw, self.front, self.wave, self.knead]
    }

    fn toward(self, to: Pose, k: f64) -> Pose {
        let now = self.values();
        let mut at = now.iter().zip(to.values()).map(|(now, to)| now + (to - now) * k);
        let mut next = || at.next().unwrap_or_default();
        Pose { pupil: next(), lid: next(), slant: next(), mouth: next(), blush: next(), turn: next(), bow: next(), paw: next(), front: next(), wave: next(), knead: next() }
    }
}

/// The `z z` over a sleeping cat, `#` one px.
const SNORE: [&str; 6] = ["######...######", "....##......##.", "...##......##..", "..##......##...", ".##......##....", "######...######"];

/// `...`, `?` and `!`, over one that thinks, wonders, or calls.
const DOTS: [&str; 4] = ["####...####...####", "####...####...####", "####...####...####", "####...####...####"];
const ASKS: [&str; 13] = ["..#####..", ".#######.", "###...###", "###...###", "......###", "....####.", "...####..", "...###...", "...###...", ".........", ".........", "...###...", "...###..."];
const CALLS: [&str; 13] = ["####", "####", "####", "####", "####", "####", "####", "####", "....", "....", "####", "####", "####"];
/// How far over the floor the lower edge of such a mark is: over its ears.
const OVER: f64 = 68.0;

/// Its ears, worried: 1 is up, 0 half down.
const EARS_BACK: f64 = -0.45;

/// How soon the next picture is due while it moves, in seconds: 60 a second
/// while it runs, jumps or hops, 30 while only a tail or a head does. A
/// little less than the time between two pictures of the screen, or the
/// next one would come just too late for it.
const QUICK: f64 = 0.012;
const SLOW: f64 = 0.028;

/// One simulation step, 120 a second, whatever the frame rate.
const TICK_MS: f64 = 1000.0 / 120.0;
/// Gravity, px/s².
const G: f64 = 2600.0;

/// JS `Math.sign`: 0 for 0.
fn sign(v: f64) -> f64 {
    if v > 0.0 {
        1.0
    } else if v < 0.0 {
        -1.0
    } else {
        0.0
    }
}
/// egg.js's `cl`: never panics when the bounds cross.
fn cl(v: f64, a: f64, b: f64) -> f64 {
    if v < a {
        a
    } else if v > b {
        b
    } else {
        v
    }
}
fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}
/// JS `Math.round` (halves toward +∞).
fn jround(v: f64) -> f64 {
    (v + 0.5).floor()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum St {
    Sit,
    Run,
    Stalk,
    Crouch,
    Air,
    Land,
    Happy,
    /// Cross at a click.
    Huff,
    Sleep,
}

/// A heart: born at `x`, `h` above the floor, rising at `vy` (slowing),
/// `t` seconds old; `k` its size, `p` its drift and wobble phase.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Heart {
    x: f64,
    h: f64,
    vy: f64,
    t: f64,
    k: f64,
    p: f64,
}

/// Every variable of egg.js, by its name there (egg.md, "Names in egg.js").
/// Times are ms on the scene clock.
#[derive(Clone, Debug, PartialEq)]
struct Sim {
    who: Character,
    /// What it is doing of itself while it sits, and since when.
    act: Option<(Act, f64)>,
    pose: Pose,
    /// What it was told, what it shows of that now, and when that next
    /// changes by itself, while the loop is parked.
    react: Reacting<Act>,
    hooked: Option<Showing<Act>>,
    hk: Option<f64>,
    /// How the person lets it react.
    hears: Reactions,
    /// The pointer is near it.
    close: bool,
    /// Clicks on it one soon after another, and the last.
    pats: u32,
    patted: f64,
    /// The window's width (`W`) and the floor (`F`, px from the top).
    w: f64,
    f: f64,
    x: f64,
    /// Height above the floor.
    y: f64,
    vx: f64,
    vy: f64,
    dir: f64,
    face: f64,
    ph: f64,
    st: St,
    t0: f64,
    cd: f64,
    bz: f64,
    bl: f64,
    sh: f64,
    lf: f64,
    nt: f64,
    /// The pointer; `None` until it is first seen (`cx=null`).
    cx: Option<f64>,
    cy: f64,
    ax: f64,
    ay: f64,
    mvd: f64,
    inp: f64,
    pk: bool,
    gh: bool,
    ex: f64,
    tr: i32,
    ca: bool,
    po: bool,
    got: bool,
    s: f64,
    c: f64,
    up: f64,
    ear: f64,
    sq: f64,
    /// The loop is running (`raf`), and its last step (`lt`).
    raf: bool,
    lt: f64,
    /// The last tick done (its time is `k * TICK_MS`).
    k: u64,
    /// The rest timer (`tm`), when it fires.
    tm: Option<f64>,
    mv: bool,
    ps: Vec<Heart>,
    rng: u32,
    reduce: bool,
    /// Power is saved: fewer pictures, and nothing of itself.
    saving: bool,
}

impl Sim {
    fn new(who: Character, i: &Inputs, n: f64) -> Sim {
        let mut s = Sim {
            react: Reacting::new(who.hooks.clone()),
            who,
            act: None,
            pose: Pose::default(),
            hooked: None,
            hk: None,
            hears: i.reactions,
            close: false,
            pats: 0,
            patted: -1e5,
            w: 0.0,
            f: 0.0,
            x: 1e5,
            y: 0.0,
            vx: 0.0,
            vy: 0.0,
            dir: 1.0,
            face: 1.0,
            ph: 0.0,
            st: St::Sit,
            t0: 0.0,
            cd: 0.0,
            bz: 0.0,
            bl: -1e4,
            sh: -1e4,
            lf: -1e4,
            nt: 0.0,
            cx: None,
            cy: 0.0,
            ax: -1e4,
            ay: 0.0,
            mvd: 0.0,
            inp: n,
            pk: false,
            gh: false,
            ex: 0.0,
            tr: 3,
            ca: false,
            po: false,
            got: false,
            s: 1.0,
            c: 0.0,
            up: 0.0,
            ear: 1.0,
            sq: 0.0,
            raf: false,
            lt: 0.0,
            k: 0,
            tm: None,
            mv: false,
            ps: Vec::new(),
            rng: 0x9e37_79b9,
            reduce: i.still,
            saving: i.saving,
        };
        s.pose = s.wants(n);
        s.size(i, n);
        s
    }

    /// `Math.random()`: a seeded xorshift32, values in [0, 1).
    fn rnd(&mut self) -> f64 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        f64::from(x >> 8) / f64::from(1u32 << 24)
    }

    /// `floor()` and `size()`: the window and the floor, a cat far outside
    /// put back in the middle, and the loop kicked.
    fn size(&mut self, i: &Inputs, n: f64) {
        self.w = f64::from(i.width);
        // egg.js stands on the footer's top edge less one pixel.
        self.f = f64::from(i.height) - 1.0;
        if self.x > self.w + 80.0 || self.x < -80.0 {
            self.x = self.w / 2.0;
        }
        self.kick(n);
    }

    fn go(&mut self, k: St, t: f64) {
        self.st = k;
        self.t0 = t;
    }
    fn spk(&mut self, h: f64, n: usize) {
        for _ in 0..n {
            let x = self.x + (self.rnd() - 0.5) * 40.0;
            let h = h + self.rnd() * 12.0;
            let vy = 50.0 + self.rnd() * 50.0;
            let k = 0.7 + self.rnd() * 0.6;
            let p = self.rnd() * 7.0;
            self.ps.push(Heart { x, h, vy, t: 0.0, k, p });
        }
    }
    fn leap(&mut self, p: bool, t: f64) {
        self.pk = false;
        self.tr -= 1;
        self.po = p;
        self.go(St::Crouch, t);
    }
    fn sit(&mut self, n: f64) {
        self.go(St::Sit, n);
        self.sh = n;
        self.bz = n + 2400.0;
    }

    /// Start the loop if it is parked: the next tick is the first after `n`.
    fn kick(&mut self, n: f64) {
        if self.raf {
            return;
        }
        self.tm = None;
        self.hk = None;
        if self.x > self.w + 80.0 || self.x < -80.0 {
            self.x = self.w / 2.0;
        }
        self.lt = n;
        self.raf = true;
        self.k = (n.max(0.0) / TICK_MS).floor() as u64;
        while (self.k + 1) as f64 * TICK_MS <= n {
            self.k += 1;
        }
    }

    /// When the picture next changes, in seconds, at `t`.
    fn next(&self, t: f64) -> Option<f64> {
        if self.raf {
            let quick = !self.ps.is_empty() || !matches!(self.st, St::Sit | St::Sleep) || self.act.is_some_and(|(act, _)| act == Act::Hop);
            return Some(t + if self.saving { SAVING } else if quick { QUICK } else { SLOW });
        }
        [self.tm, self.hk].into_iter().flatten().min_by(f64::total_cmp).map(|due| due / 1e3)
    }

    /// The loop stopped: a timer for a blink or a swish, or sleep.
    fn rest(&mut self) {
        self.tm = None;
        let bout = self.hooked.filter(|showing| showing.held && !showing.does.is_still() && !self.reduce).map(|showing| self.bout(showing, self.lt).1);
        let due = self.react.due().map(|due| due * 1e3);
        self.hk = [bout, due].into_iter().flatten().min_by(f64::total_cmp).filter(|_| self.st != St::Sleep);
        if self.reduce || self.st == St::Sleep {
            return;
        }
        let n = self.lt;
        if self.saving {
            // Nothing to do of itself but to fall asleep.
            self.tm = (!self.is_called()).then_some((self.inp + self.who.habits.naps_after * 1e3 + 1.0).max(n));
            return;
        }
        self.tm = Some(n + 2500.0 + self.rnd() * 4000.0);
    }

    fn fire(&mut self, n: f64) {
        self.tm = None;
        if n - self.inp > self.who.habits.naps_after * 1e3 && !self.is_called() {
            self.st = St::Sleep;
            self.sq = 0.3;
        } else if self.hooked.is_none() && !self.who.habits.acts.is_empty() && self.rnd() < 0.6 {
            let at = (self.rnd() * self.who.habits.acts.len() as f64) as usize;
            self.does(self.who.habits.acts[at], n);
        } else if self.hooked.is_some() || self.rnd() < 0.5 {
            self.bl = n;
            self.bz = n + 160.0;
        } else {
            self.sh = n;
            self.bz = n + 2400.0;
        }
        self.kick(n);
    }

    /// Whether what it is doing matters too much to fall asleep over.
    fn is_called(&self) -> bool {
        self.hooked.is_some_and(|showing| showing.event.weight() == Weight::Much)
    }

    /// Begin `act`.
    fn does(&mut self, act: Act, n: f64) {
        self.act = Some((act, n));
        self.bz = n + act.lasts().min(700.0).max(if act == Act::Loaf { 0.0 } else { act.lasts() });
    }

    /// Run every tick and timer up to `until` (ms).
    fn advance(&mut self, until: f64) {
        loop {
            if self.raf {
                let n = (self.k + 1) as f64 * TICK_MS;
                if n > until {
                    break;
                }
                self.k += 1;
                self.tick(n);
            } else if let Some(due) = self.hk.filter(|due| *due <= until && self.tm.is_none_or(|tm| *due <= tm)) {
                self.kick(due);
            } else if let Some(due) = self.tm.filter(|d| *d <= until) {
                self.fire(due);
            } else {
                break;
            }
        }
    }

    fn tick(&mut self, n: f64) {
        let dt = cl((n - self.lt) / 1e3, 0.0, 0.05);
        self.lt = n;
        self.update(dt, n);
        let busy = dt == 0.0
            || !matches!(self.st, St::Sit | St::Sleep)
            || n < self.bz
            || !self.ps.is_empty()
            || self.mv
            || n < self.nt + 50.0;
        if self.reduce || !busy {
            self.raf = false;
            self.rest();
        }
    }

    /// egg.js's `update(dt, n)`, line by line.
    fn update(&mut self, dt: f64, n: f64) {
        self.follow_hooks(n);
        // What matters it does where it is; the pointer waits. While it
        // only thinks along, it still comes when the pointer goes far.
        let attends = self.hooked.is_some_and(|showing| !showing.held || showing.event.weight() == Weight::Much);
        let hv = self.cx.is_some();
        let cx = self.cx.unwrap_or(0.0);
        let q = if hv { cx - self.x } else { 0.0 };
        let dx = if hv && !attends { cl(cx, 24.0, self.w - 24.0) - self.x } else { 0.0 };
        let ad = dx.abs();
        let h = if hv && self.hooked.is_none() { self.f - self.cy } else { 0.0 };
        let rc = self.who.habits.reach / self.who.looks.size + self.ex * 40.0;
        let nd = h - 44.0;
        let tu = if self.st == St::Sleep {
            0.35
        } else if hv && self.st != St::Run {
            cl(-(self.f - self.cy - self.y - 34.0).atan2(q.abs() + 8.0) * 0.55, -0.7, 0.2)
        } else {
            0.0
        };
        if q.abs() > 8.0 && !matches!(self.st, St::Run | St::Air) {
            self.dir = sign(q);
        }
        if self.reduce {
            self.face = self.dir;
            self.hold_still(tu, n);
            return;
        }
        if matches!(self.st, St::Sit | St::Stalk) {
            self.st = St::Sit;
            if hv && ad >= (self.who.habits.stays_put / self.who.looks.size).max(16.0) {
                if n > self.nt {
                    self.go(St::Run, n);
                    if ad > 120.0 {
                        self.ex = 0.0;
                    }
                }
            } else if hv && h > 50.0 && h < 340.0 && (self.pk || !self.gh) {
                if nd > rc {
                    if (self.tr > 0 || self.pk) && n > self.cd {
                        self.leap(false, n);
                    }
                } else if self.pk && n > self.cd {
                    self.leap(false, n);
                } else if !self.ca && !self.gh {
                    self.st = St::Stalk;
                    if n - self.mvd > 2600.0 {
                        self.leap(true, n);
                    }
                }
            }
        }
        match self.st {
            St::Run => {
                let a = 1500.0 * dt;
                self.vx += cl(sign(dx) * (30.0 + ad * 2.6).min(self.who.habits.speed / self.who.looks.size) - self.vx, -a, a);
                self.x += self.vx * dt;
                if self.vx.abs() > 5.0 {
                    self.dir = sign(self.vx);
                }
                self.ph += dt * self.vx.abs() * 1.57 / (3.0 + self.vx.abs() / 60.0).min(8.0);
                if ad < 2.5 && self.vx.abs() < 60.0 {
                    self.vx = 0.0;
                    self.sit(n);
                }
            }
            St::Crouch if n - self.t0 > if self.po { 120.0 } else { 230.0 } => {
                self.got = nd <= rc;
                self.vy = (2.0 * G * (cl(nd, 14.0, rc) + 4.0)).sqrt();
                self.vx = cl(dx * G / self.vy * if self.po { 1.0 } else { 0.85 }, -320.0, 320.0);
                self.go(St::Air, n);
            }
            St::Air => {
                let was = self.vy;
                self.vy -= G * dt;
                self.y += self.vy * dt;
                self.x = cl(self.x + self.vx * dt, -60.0, self.w + 60.0);
                if was > 0.0 && self.vy <= 0.0 && self.got && self.po {
                    self.spk(self.y + 46.0, 8);
                    self.ca = true;
                }
                if self.y <= 0.0 {
                    self.y = 0.0;
                    self.vx = 0.0;
                    if !self.got {
                        self.ex = (self.ex + 1.0).min(3.0);
                    }
                    self.go(St::Land, n);
                    self.cd = n + 350.0;
                    self.lf = n;
                    self.bz = self.bz.max(n + 900.0);
                }
            }
            St::Land if n - self.t0 > 170.0 => {
                if self.po && self.got {
                    self.go(St::Happy, n);
                } else {
                    let gave_up = !self.got && self.tr <= 0;
                    self.sit(n);
                    if gave_up {
                        self.does(Act::Sulk, n);
                    }
                }
            }
            St::Huff if n - self.t0 > 1100.0 => self.sit(n),
            St::Happy => {
                if (n - self.t0) % 240.0 < dt * 1e3 && n - self.t0 < 1e3 {
                    self.spk(46.0, 1);
                }
                if n - self.t0 > 1500.0 {
                    self.sit(n);
                }
            }
            _ => {}
        }
        for p in &mut self.ps {
            p.t += dt;
            p.h += p.vy * dt;
            p.vy *= 1.0 - dt * 1.2;
        }
        self.ps.retain(|p| p.t <= 1.4);
        if self.hooked.is_some() {
            self.act = self.hooked.filter(|_| self.st == St::Sit).and_then(|showing| self.bout(showing, n).0);
        } else if self.act.is_some_and(|(act, since)| self.st != St::Sit || n - since > act.lasts()) {
            self.act = None;
        }
        self.hops(n, dt);
        let act = self.act.map(|(act, _)| act);
        let low = act == Some(Act::Loaf);
        let tu = match act {
            Some(Act::Wash) => 0.3 + (n / 110.0).sin() * 0.12,
            Some(Act::Yawn) => -0.3,
            Some(Act::Stretch) => -0.35,
            Some(Act::Sulk) => 0.28,
            Some(Act::Look) => (n / 420.0).sin() * 0.16,
            Some(act) => act.nose().unwrap_or(tu),
            None => tu,
        };
        let k = 1.0 - (-dt * 14.0).exp();
        let o = [self.s, self.c, self.up, self.ear, self.sq, self.face];
        let cr = matches!(self.st, St::Crouch | St::Stalk | St::Sleep);
        let sitting = matches!(self.st, St::Sit | St::Happy | St::Huff) && !low && act != Some(Act::Stretch);
        self.s += (f64::from(u8::from(sitting)) - self.s) * k;
        let crouched = if act == Some(Act::EarsDown) { 0.5 } else { f64::from(u8::from(cr || low)) };
        self.c += (crouched - self.c) * k;
        self.up += (tu - self.up) * k;
        let ear = if act == Some(Act::EarsDown) {
            EARS_BACK
        } else if matches!(self.st, St::Air | St::Huff) || act == Some(Act::Sulk) {
            0.0
        } else if n - self.inp < 2500.0 || self.st != St::Sit || self.hooked.is_some() {
            1.0
        } else {
            0.3
        };
        self.ear += (ear - self.ear) * k;
        let sq = if cr {
            0.28
        } else if self.st == St::Land {
            0.5
        } else if self.st == St::Air {
            if self.vy > 0.0 { -0.1 } else { -0.03 }
        } else {
            0.0
        };
        if act != Some(Act::Hop) {
            self.sq += (sq - self.sq) * (1.0 - (-dt * 30.0).exp());
        }
        self.face = cl(self.face + sign(self.dir - self.face) * dt * 10.0, -1.0, 1.0);
        let held = self.pose;
        self.pose = held.toward(self.wants(n), k);
        let moved = held.values().iter().zip(self.pose.values()).any(|(was, is)| (was - is).abs() > 0.002);
        let now = [self.s, self.c, self.up, self.ear, self.sq, self.face];
        self.mv = moved || now.iter().zip(o).any(|(v, w)| (v - w).abs() > 0.002);
    }

    /// The pose this moment wants.
    fn wants(&self, n: f64) -> Pose {
        let calm = match self.who.looks.eyes {
            Eyes::Round => Pose { pupil: 0.6, ..Pose::default() },
            Eyes::Sleepy => Pose { pupil: 0.45, lid: 0.4, ..Pose::default() },
            Eyes::Sharp => Pose { pupil: 0.25, lid: 0.2, slant: 0.5, ..Pose::default() },
        };
        match self.st {
            St::Sit => match self.act {
                None => calm,
                Some((Act::Wash, _)) => Pose { lid: 1.0, paw: 1.0, mouth: 0.25, ..calm },
                Some((Act::Yawn, since)) => {
                    let wide = (PI * (n - since) / Act::Yawn.lasts()).sin().max(0.0);
                    Pose { lid: 1.0, mouth: 1.2 * wide, ..calm }
                }
                Some((Act::Stretch, _)) => Pose { lid: 1.0, bow: 1.0, ..calm },
                Some((Act::Loaf, _)) => Pose { pupil: 0.2, lid: (calm.lid + 0.35).min(0.7), ..calm },
                Some((Act::Look, since)) => Pose { pupil: 0.8, turn: -((n - since) / 420.0).sin(), ..calm },
                Some((Act::Sulk, _)) => Pose { lid: 0.45, slant: -0.8, blush: 1.0, turn: -0.9, ..calm },
                Some((Act::LookUp, _)) => Pose { pupil: 0.7, ..Pose::default() },
                Some((Act::LookAtYou, _)) => Pose { pupil: 0.85, front: 1.0, ..Pose::default() },
                Some((Act::Wave, _)) => Pose { pupil: 0.85, front: 1.0, wave: 1.0, mouth: 0.4, ..Pose::default() },
                Some((Act::Tilt, _)) => Pose { pupil: 1.0, front: 1.0, ..Pose::default() },
                Some((Act::Knead, _)) => Pose { lid: 1.0, knead: 1.0, ..Pose::default() },
                Some((Act::Hop, _)) => Pose { lid: 1.0, mouth: 0.5, blush: 1.0, front: 0.6, ..Pose::default() },
                Some((Act::EarsDown, _)) => Pose { pupil: 0.95, lid: 0.12, slant: -1.0, front: 1.0, ..Pose::default() },
                Some((Act::Purr, _)) => Pose { lid: 1.0, mouth: 0.35, blush: 1.0, ..Pose::default() },
            },
            St::Run => Pose { pupil: 0.9, mouth: 0.3, lid: calm.lid * 0.4, ..calm },
            St::Stalk | St::Crouch => Pose { pupil: 1.0, lid: 0.12, slant: 0.35, ..Pose::default() },
            St::Air => Pose { pupil: 1.0, mouth: 0.7, ..Pose::default() },
            St::Land => Pose { pupil: 0.8, lid: 0.25, ..calm },
            St::Happy => Pose { lid: 1.0, mouth: 0.35, blush: 1.0, ..Pose::default() },
            St::Huff => Pose { pupil: 0.15, lid: 0.3, slant: 1.0, mouth: 0.75, ..Pose::default() },
            St::Sleep => Pose { lid: 1.0, ..Pose::default() },
        }
    }

    /// Told `event`: it does what its file says to that. One asleep wakes
    /// for what matters, and for nothing else.
    fn hear(&mut self, event: Event, n: f64) {
        if !self.hears.hears(event) {
            return;
        }
        let was = (self.react.showing(), self.react.due());
        self.react.hear(event, n / 1e3, Act::seconds);
        if was == (self.react.showing(), self.react.due()) {
            return;
        }
        if event.weight() == Weight::Much && self.who.hooks.of(event).is_some() {
            self.inp = n;
            if self.st == St::Sleep {
                self.st = St::Sit;
                self.sq = -0.2;
            }
        }
        if self.st != St::Sleep {
            self.kick(n);
        }
    }

    /// Take up what it shows of what it was told, as it is at `n`.
    fn follow_hooks(&mut self, n: f64) {
        self.react.advance(n / 1e3, Act::seconds);
        let showing = self.react.showing().filter(|_| self.st != St::Sleep);
        if showing == self.hooked {
            return;
        }
        self.hooked = showing;
        self.act = None;
        // Time to come into the pose, or out of it, before the loop parks.
        self.bz = self.bz.max(n + 300.0);
        let Some(showing) = showing else { return };
        if showing.does == Act::Purr && !self.reduce {
            self.spk(46.0, 4);
        }
    }

    /// What it does of a hook at `n`, since when, and when its next bout
    /// begins: one that moves, held, is done now and then.
    fn bout(&mut self, showing: Showing<Act>, n: f64) -> (Option<(Act, f64)>, f64) {
        let (act, since) = (showing.does, showing.since * 1e3);
        if act.is_still() || self.reduce {
            return (Some((act, since)), f64::INFINITY);
        }
        let every = act.lasts() * BOUTS;
        // The bouts begin at 0, 1, 3, 7, 15… times `every`.
        let bout = if showing.held { ((n - since).max(0.0) / every + 1.0).log2().floor() } else { 0.0 };
        let begun = since + (bout.exp2() - 1.0) * every;
        let again = if showing.held { since + ((bout + 1.0).exp2() - 1.0) * every } else { f64::INFINITY };
        if n - begun < act.lasts() {
            self.bz = self.bz.max(begun + act.lasts());
            return (Some((act, begun)), again);
        }
        // Between two calls it goes on looking.
        let between = if act == Act::Wave { Some((Act::LookAtYou, begun)) } else { None };
        (between, again)
    }

    /// Up and down in its two hops; back on the floor when it stops short.
    fn hops(&mut self, n: f64, dt: f64) {
        match self.act {
            Some((Act::Hop, since)) => (self.y, self.sq) = hop(n - since),
            _ if self.st == St::Sit && self.y > 0.0 => self.y = (self.y - dt * 300.0).max(0.0),
            _ => {}
        }
    }

    /// Motion turned off: it takes the pose at once and holds it. `tu` is
    /// where its nose points.
    fn hold_still(&mut self, tu: f64, n: f64) {
        self.act = self.hooked.map(|showing| (showing.does, n));
        let act = self.act.map(|(act, _)| act);
        self.up = act.and_then(Act::nose).unwrap_or(tu);
        self.ear = match act {
            Some(Act::EarsDown) => EARS_BACK,
            Some(Act::Sulk) => 0.0,
            _ => 1.0,
        };
        self.c = if act == Some(Act::EarsDown) { 0.5 } else { 0.0 };
        self.pose = self.wants(n);
    }

    /// The pointer moved to (px, py) (`aim`).
    fn aim(&mut self, px: f64, py: f64, n: f64) {
        // `px-cx` with cx null is px in JS.
        if (px - self.cx.unwrap_or(0.0)).abs() + (py - self.cy).abs() < 2.0 {
            return;
        }
        if n - self.inp > 1500.0 || self.st == St::Sleep {
            self.nt = n + 260.0;
        }
        if (px - self.ax).hypot(py - self.ay) > 24.0 {
            self.ax = px;
            self.ay = py;
            self.tr = 3;
            self.ca = false;
            self.pk = self.st != St::Sleep;
        }
        self.cx = Some(px);
        self.cy = py;
        self.mvd = n;
        self.inp = n;
        self.gh = false;
        if self.st == St::Sleep {
            self.st = St::Sit;
            self.sq = -0.2;
        }
        self.kick(n);
    }

    fn near(&self, px: f64, py: f64) -> bool {
        (px - self.x).abs() < 40.0 && py > self.f - self.y - 64.0 && py < self.f + 10.0
    }

    /// A pat: happy or cross as its file says, if it is sitting, stalking
    /// or asleep.
    fn pet(&mut self, n: f64) {
        self.inp = n;
        if self.who.hooks.of(Event::Pressed).is_some() && self.hears.hears(Event::Pressed) {
            return self.hear(Event::Pressed, n);
        }
        if self.reduce || !matches!(self.st, St::Sit | St::Stalk | St::Sleep | St::Huff) {
            return;
        }
        self.pats = if n - self.patted < 6000.0 { self.pats + 1 } else { 1 };
        self.patted = n;
        let huffs = match self.who.habits.clicked {
            Clicked::Purrs => false,
            Clicked::Huffs => true,
            Clicked::HuffsFirst => self.pats < 3,
        };
        self.go(if huffs { St::Huff } else { St::Happy }, n);
        self.kick(n);
    }

    /// The pointer as the shell reports it changed from `before` to `p`.
    fn pointer(&mut self, before: Option<Pointer>, p: Pointer, n: f64) {
        let (px, py) = (f64::from(p.x), f64::from(p.y));
        let moved = before.is_none_or(|q| (q.x, q.y) != (p.x, p.y));
        let pressed = p.clicks != before.map_or(0, |q| q.clicks);
        let left = before.is_some_and(|q| q.inside) && !p.inside;
        // It comes near inside 90 px, and is away again outside 130.
        let far = (px - self.x).hypot(py - (self.f - self.y - 30.0));
        let close = p.inside && far < if self.close { 130.0 } else { 90.0 };
        if close != std::mem::replace(&mut self.close, close) {
            self.hear(if close { Event::PointerNear } else { Event::PointerAway }, n);
        }
        // pointermove
        if p.inside && moved {
            self.aim(px, py, n);
        }
        // pointerdown: on the cat a pat, else an aim.
        if pressed {
            if self.near(px, py) {
                self.pet(n);
            } else {
                self.aim(px, py, n);
            }
        }
        // mouseout through a side: the cat runs to that edge.
        if left && !(px > 40.0 && px < self.w - 40.0) {
            let to = if px < self.w / 2.0 { -1.0 } else { self.w + 1.0 };
            self.aim(to, py, n);
        }
    }

    /// The person lets it react so from now on: what it was told is
    /// forgotten.
    fn lets(&mut self, reactions: Reactions, n: f64) {
        self.hears = reactions;
        self.react = Reacting::new(self.who.hooks.clone());
        if self.st != St::Sleep {
            self.kick(n);
        }
    }

    /// Motion turned off (or on). egg.js reads reduced motion once; here it
    /// can change, so the cat sits down where it is.
    fn set_reduce(&mut self, on: bool, n: f64) {
        self.reduce = on;
        if on {
            (self.y, self.vx, self.vy, self.st, self.s, self.c, self.sq) = (0.0, 0.0, 0.0, St::Sit, 1.0, 0.0, 0.0);
            self.act = None;
            self.pose = self.wants(n);
            self.ps.clear();
            self.raf = false;
            self.tm = None;
        }
        self.kick(n);
    }
}

// ---------- drawing ----------

/// A 2D affine transform, as a canvas holds it: screen = (a x + c y + e,
/// b x + d y + f).
#[derive(Clone, Copy, Debug)]
struct Af {
    a: f64,
    b: f64,
    c: f64,
    d: f64,
    e: f64,
    f: f64,
}

impl Af {
    fn at(x: f64, y: f64) -> Af {
        Af { a: 1.0, b: 0.0, c: 0.0, d: 1.0, e: x, f: y }
    }
    fn translate(self, x: f64, y: f64) -> Af {
        Af { e: self.e + self.a * x + self.c * y, f: self.f + self.b * x + self.d * y, ..self }
    }
    fn scale(self, x: f64, y: f64) -> Af {
        Af { a: self.a * x, b: self.b * x, c: self.c * y, d: self.d * y, ..self }
    }
    fn rotate(self, th: f64) -> Af {
        let (s, c) = th.sin_cos();
        Af { a: self.a * c + self.c * s, b: self.b * c + self.d * s, c: -self.a * s + self.c * c, d: -self.b * s + self.d * c, ..self }
    }
    fn apply(&self, x: f64, y: f64) -> (f64, f64) {
        (self.a * x + self.c * y + self.e, self.b * x + self.d * y + self.f)
    }
    /// Screen to local; `None` when the transform is flat (a turn passing
    /// through face 0 draws nothing, as on a canvas).
    fn inverse(&self) -> Option<impl Fn(f64, f64) -> (f64, f64)> {
        let det = self.a * self.d - self.b * self.c;
        if det.abs() < 1e-9 {
            return None;
        }
        let m = *self;
        Some(move |x: f64, y: f64| {
            let (x, y) = (x - m.e, y - m.f);
            ((m.d * x - m.c * y) / det, (-m.b * x + m.a * y) / det)
        })
    }
}

/// A filled canvas path, in local coordinates.
enum Shape {
    Ellipse(f64, f64, f64, f64),
    /// A round-capped, round-joined stroke along points, radius r.
    Stroke(Vec<(f64, f64)>, f64),
    Poly(Vec<(f64, f64)>),
}

impl Shape {
    fn bounds(&self) -> (f64, f64, f64, f64) {
        let pts = |p: &[(f64, f64)], r: f64| {
            p.iter().fold((f64::MAX, f64::MAX, f64::MIN, f64::MIN), |(a, b, c, d), &(x, y)| (a.min(x - r), b.min(y - r), c.max(x + r), d.max(y + r)))
        };
        match self {
            Shape::Ellipse(u, v, rx, ry) => (u - rx, v - ry, u + rx, v + ry),
            Shape::Stroke(p, r) => pts(p, *r),
            Shape::Poly(p) => pts(p, 0.0),
        }
    }

    /// Which steps along the line from `at` by `by` lie inside it, first to
    /// last, for a shape no line leaves and enters again: an ellipse, or a
    /// stroke of one segment. So a row is worked out once, not at each sample.
    fn along(&self, at: (f64, f64), by: (f64, f64)) -> Option<(f64, f64)> {
        let round = |(u, v): (f64, f64), rx: f64, ry: f64| {
            let (x, y, dx, dy) = ((at.0 - u) / rx, (at.1 - v) / ry, by.0 / rx, by.1 / ry);
            let (a, b, c) = (dx * dx + dy * dy, x * dx + y * dy, x * x + y * y - 1.0);
            let root = (b * b - a * c).max(0.0).sqrt();
            (rx > 0.0 && ry > 0.0 && b * b >= a * c).then(|| ((-b - root) / a, (-b + root) / a))
        };
        match self {
            Shape::Ellipse(u, v, rx, ry) => round((*u, *v), *rx, *ry),
            Shape::Stroke(p, r) => {
                let (from, to) = (p[0], p[p.len() - 1]);
                let (dx, dy) = (to.0 - from.0, to.1 - from.1);
                let long = dx.hypot(dy);
                // Between its two ends, and no more than `r` from its middle.
                let (x, y) = (at.0 - from.0, at.1 - from.1);
                let ends = between((x * dx + y * dy) / long, (by.0 * dx + by.1 * dy) / long, 0.0, long);
                let sides = between((x * dy - y * dx) / long, (by.0 * dy - by.1 * dx) / long, -r, *r);
                let middle = ends.zip(sides).map(|(a, b)| (a.0.max(b.0), a.1.min(b.1))).filter(|(from, to)| from <= to);
                [round(from, *r, *r), round(to, *r, *r), middle].into_iter().flatten().reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
            }
            Shape::Poly(_) => None,
        }
    }
}

/// Whether the outline through `corners` goes round this point.
fn encloses(corners: &[(f64, f64)], x: f64, y: f64) -> bool {
    let mut inside = false;
    let mut j = corners.len() - 1;
    for i in 0..corners.len() {
        let ((xi, yi), (xj, yj)) = (corners[i], corners[j]);
        if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// The steps at which `at`, going on by `by` each, is from `least` to `most`.
fn between(at: f64, by: f64, least: f64, most: f64) -> Option<(f64, f64)> {
    if by.abs() < 1e-12 {
        return (least <= at && at <= most).then_some((f64::MIN, f64::MAX));
    }
    let (one, other) = ((least - at) / by, (most - at) / by);
    Some((one.min(other), one.max(other)))
}

fn quad(x1: f64, y1: f64, qx: f64, qy: f64, x2: f64, y2: f64) -> Vec<(f64, f64)> {
    (0..=16)
        .map(|i| {
            let t = f64::from(i) / 16.0;
            let u = 1.0 - t;
            (u * u * x1 + 2.0 * u * t * qx + t * t * x2, u * u * y1 + 2.0 * u * t * qy + t * t * y2)
        })
        .collect()
}

/// A canvas `arc` (clockwise from `a0` to `a1`) as points.
fn arc(cx: f64, cy: f64, r: f64, a0: f64, a1: f64) -> Vec<(f64, f64)> {
    let a1 = if a1 < a0 { a1 + 2.0 * PI } else { a1 };
    (0..=12).map(|i| a0 + (a1 - a0) * f64::from(i) / 12.0).map(|a| (cx + r * a.cos(), cy + r * a.sin())).collect()
}

/// The grid the paths fill, 1 px a pixel, top-left at (x0, y0).
struct Grid {
    x0: f64,
    y0: f64,
    w: usize,
    h: usize,
    inks: Vec<Option<Ink>>,
}

impl Grid {
    /// Covering the box (x0, y0)-(x1, y1), on whole px.
    fn new(x0: f64, y0: f64, x1: f64, y1: f64) -> Grid {
        let (x0, y0) = (x0.floor(), y0.floor());
        let size = |from: f64, to: f64| ((to - from).ceil().max(0.0) as usize).min(4096);
        let (w, h) = (size(x0, x1), size(y0, y1));
        Grid { x0, y0, w, h, inks: vec![None; w * h] }
    }

    /// Fill `shape` (local, under `m`) with `ink`: each pixel at least a
    /// third covered (3x3 samples), so thin strokes (the eyes' 1.3 px
    /// lines, a blink) stay. A stroke is filled one segment at a time, each
    /// over its own box only.
    fn fill(&mut self, m: &Af, shape: &Shape, ink: Ink) {
        self.fill_on(m, shape, ink, &[]);
    }

    /// As `fill`, but only where the grid already has one of `on` (a stripe
    /// stays on the coat); none named, anywhere.
    fn fill_on(&mut self, m: &Af, shape: &Shape, ink: Ink, on: &[Ink]) {
        let Some(inv) = m.inverse() else { return };
        let boxed = |x0: f64, y0: f64, x1: f64, y1: f64| {
            let c = [m.apply(x0, y0), m.apply(x1, y0), m.apply(x0, y1), m.apply(x1, y1)];
            c.iter().fold((f64::MAX, f64::MAX, f64::MIN, f64::MIN), |(a, b, c, d), &(x, y)| (a.min(x), b.min(y), c.max(x), d.max(y)))
        };
        let (bx0, by0, bx1, by1) = shape.bounds();
        let (sx0, sy0, sx1, sy1) = boxed(bx0, by0, bx1, by1);
        // Samples: 3 a pixel each way, over the shape's box on the grid.
        let to = |v: f64, o: f64, n: usize| cl(((v - o) * 3.0).floor(), 0.0, (n * 3) as f64) as usize;
        let (i0, i1) = (to(sx0, self.x0, self.w), (to(sx1, self.x0, self.w) + 1).min(self.w * 3));
        let (j0, j1) = (to(sy0, self.y0, self.h), (to(sy1, self.y0, self.h) + 1).min(self.h * 3));
        if i0 >= i1 || j0 >= j1 {
            return;
        }
        // On whole pixels, each 3 samples by 3.
        let ((i0, i1), (j0, j1)) = ((i0 / 3 * 3, i1.next_multiple_of(3)), (j0 / 3 * 3, j1.next_multiple_of(3)));
        let (mw, mh) = (i1 - i0, j1 - j0);
        let mut mask = vec![false; mw * mh];
        let step = 1.0 / 3.0;
        // From one sample to the next along a row, in local coordinates.
        let along = {
            let (from, to) = (inv(0.0, 0.0), inv(step, 0.0));
            (to.0 - from.0, to.1 - from.1)
        };
        let mut mark = |(x0, y0, x1, y1): (f64, f64, f64, f64), shape: &Shape| {
            let (a0, a1) = (to(x0, self.x0, self.w).max(i0), (to(x1, self.x0, self.w) + 1).min(i1));
            let (b0, b1) = (to(y0, self.y0, self.h).max(j0), (to(y1, self.y0, self.h) + 1).min(j1));
            for j in b0..b1 {
                let sample = |i: usize| inv(self.x0 + (i as f64 + 0.5) * step, self.y0 + (j as f64 + 0.5) * step);
                let row = &mut mask[(j - j0) * mw..][..mw];
                if let Shape::Poly(corners) = shape {
                    let inside = |i: usize| {
                        let (x, y) = sample(i);
                        encloses(corners, x, y)
                    };
                    (a0..a1).filter(|i| inside(*i)).for_each(|i| row[i - i0] = true);
                } else if let Some((first, last)) = shape.along(sample(0), along) {
                    let (first, end) = (cl(first.ceil(), a0 as f64, a1 as f64) as usize, cl(last.floor() + 1.0, a0 as f64, a1 as f64) as usize);
                    row[first - i0..end.max(first) - i0].fill(true);
                }
            }
        };
        match shape {
            Shape::Stroke(pts, r) if pts.len() > 1 => {
                for s in pts.windows(2) {
                    let one = Shape::Stroke(s.to_vec(), *r);
                    let (x0, y0, x1, y1) = one.bounds();
                    mark(boxed(x0, y0, x1, y1), &one);
                }
            }
            _ => mark((sx0, sy0, sx1, sy1), shape),
        }
        // A pixel is filled when 3 of its 9 samples are.
        for (down, rows) in mask.chunks_exact(mw * 3).enumerate() {
            let (first, rest) = rows.split_at(mw);
            let (second, third) = rest.split_at(mw);
            let cells = &mut self.inks[(j0 / 3 + down) * self.w + i0 / 3..][..mw / 3];
            let samples = first.as_chunks::<3>().0.iter().zip(second.as_chunks::<3>().0).zip(third.as_chunks::<3>().0);
            for (cell, ((first, second), third)) in cells.iter_mut().zip(samples) {
                let count = |three: &[bool; 3]| u8::from(three[0]) + u8::from(three[1]) + u8::from(three[2]);
                if count(first) + count(second) + count(third) >= 3 && (on.is_empty() || cell.is_some_and(|under| on.contains(&under))) {
                    *cell = Some(ink);
                }
            }
        }
    }

    /// Each run of one ink along a row as one rectangle.
    fn runs(&self, alpha: f32, out: &mut Vec<Draw>) {
        for j in 0..self.h {
            let row = &self.inks[j * self.w..(j + 1) * self.w];
            let mut start = 0;
            for run in row.chunk_by(|a, b| a == b) {
                if let Some(ink) = run[0] {
                    let (x, y) = ((self.x0 + start as f64) as f32, (self.y0 + j as f64) as f32);
                    out.push(Draw { x, y, w: run.len() as f32, h: 1.0, ink: ink as usize, alpha });
                }
                start += run.len();
            }
        }
    }
}

/// egg.js's drawing pass: 0 the fattened outline, 1 the fill.
struct Pen<'g> {
    g: &'g mut Grid,
    fill: bool,
}

impl Pen<'_> {
    /// `ink`: a stroke `w` wide (4 wider, in the outline colour, on the
    /// outline pass).
    fn ink(&mut self, m: &Af, pts: Vec<(f64, f64)>, w: f64, col: Ink) {
        let (w, col) = if self.fill { (w, col) } else { (w + 4.0, Ink::Outline) };
        if w > 0.0 {
            self.g.fill(m, &Shape::Stroke(pts, w / 2.0), col);
        }
    }
    fn seg(&mut self, m: &Af, (x1, y1): (f64, f64), (x2, y2): (f64, f64), w: f64, col: Ink, q: Option<(f64, f64)>) {
        let pts = match q {
            None => vec![(x1, y1), (x2, y2)],
            Some((qx, qy)) => quad(x1, y1, qx, qy, x2, y2),
        };
        self.ink(m, pts, w, col);
    }
    fn ell(&mut self, m: &Af, u: f64, v: f64, rx: f64, ry: f64, col: Ink) {
        let (e, col) = if self.fill { (0.0, col) } else { (2.0, Ink::Outline) };
        self.g.fill(m, &Shape::Ellipse(u, v, rx + e, ry + e), col);
    }
    /// An ear: a triangle at angle `th` on the head, folded to `side` (-1
    /// is back) as the ears drop (`up` 0), with its inside.
    fn ear(&mut self, m: &Af, (th, side): (f64, f64), up: f64, col: Ink, tuft: bool) {
        let t = th + side * (1.0 - up) * 0.5;
        let e = |a: f64, r: f64| (a.sin() * r * 1.12, -a.cos() * r);
        let tip = e(t + 0.06 * up, 17.0 + up * 3.0);
        let pts = vec![e(t - 0.42, 9.5), tip, e(t + 0.4, 9.5)];
        if self.fill {
            self.g.fill(m, &Shape::Poly(pts), col);
            let inner = vec![e(t - 0.2, 10.5), e(t + 0.05 * up, 14.0 + up * 3.0), e(t + 0.24, 10.5)];
            self.g.fill(m, &Shape::Poly(inner), Ink::Nose);
        } else {
            let ring = vec![pts[0], pts[1], pts[2], pts[0]];
            self.g.fill(m, &Shape::Poly(pts), Ink::Outline);
            self.g.fill(m, &Shape::Stroke(ring, 2.0), Ink::Outline);
        }
        if tuft {
            // Two short hairs, in the outline's colour: a tuft, not a horn.
            for lean in [-0.05, 0.1] {
                let end = e(t + 0.06 * up + lean, 21.0 + up * 3.5);
                self.g.fill(m, &Shape::Stroke(vec![tip, end], 0.6), Ink::Outline);
            }
        }
    }
    /// A mark on the coat: drawn only on the fill, only on `on`.
    fn mark(&mut self, m: &Af, shape: &Shape, col: Ink, on: &[Ink]) {
        if self.fill {
            self.g.fill_on(m, shape, col, on);
        }
    }
}

/// A point `t` of the way along the curve from `a` over `q` to `b`, and the
/// way up from it, 1 long.
fn along(a: (f64, f64), q: (f64, f64), b: (f64, f64), t: f64) -> ((f64, f64), (f64, f64)) {
    let u = 1.0 - t;
    let at = (u * u * a.0 + 2.0 * u * t * q.0 + t * t * b.0, u * u * a.1 + 2.0 * u * t * q.1 + t * t * b.1);
    let (dx, dy) = (2.0 * u * (q.0 - a.0) + 2.0 * t * (b.0 - q.0), 2.0 * u * (q.1 - a.1) + 2.0 * t * (b.1 - q.1));
    let long = dx.hypot(dy).max(1e-6);
    (at, (dy / long, -dx / long))
}

/// What a coat's marks may lie on.
const COAT: &[Ink] = &[Ink::Fur, Ink::Far];

impl Sim {
    /// The marks on its head, then its muzzle, eyes, nose, mouth and
    /// whiskers, in head coordinates. It looks to the right; `turn` slides
    /// the whole face round the head.
    fn face(&self, g: &mut Grid, m: &Af, n: f64) {
        let Pose { slant, mouth, blush, turn, front, .. } = self.pose;
        let line = |points: &[(f64, f64)], w: f64| Shape::Stroke(points.to_vec(), w / 2.0);
        match self.who.looks.coat {
            Coat::Plain => {}
            Coat::Tabby => {
                for (x, lean, long) in [(-2.5, -0.8, 4.0), (2.2, 0.0, 5.2), (6.8, 0.9, 4.0)] {
                    g.fill_on(m, &line(&[(x + lean, -12.0), (x, -12.0 + long)], 2.2), Ink::Mark, COAT);
                }
                for y in [-0.5, 3.5] {
                    g.fill_on(m, &line(&[(-14.0, y - 0.6), (-8.0, y + 0.4)], 1.9), Ink::Mark, COAT);
                }
            }
            Coat::Patches => {
                g.fill_on(m, &Shape::Ellipse(-5.5, -5.5, 8.5, 8.0), Ink::Mark, COAT);
                g.fill_on(m, &Shape::Ellipse(11.5, -6.5, 5.5, 7.0), Ink::Spot, COAT);
            }
            Coat::Points => g.fill_on(m, &Shape::Ellipse(5.5 + turn * 2.0, 2.2, 8.5, 7.5), Ink::Mark, COAT),
            Coat::Tuxedo => g.fill_on(m, &Shape::Poly(vec![(5.0, -9.0), (2.0, 4.0), (9.0, 4.0)]), Ink::Pale, COAT),
        }
        let m = &m.translate(lerp(turn * 3.2, -4.4, front), 0.0);
        let anywhere = &[Ink::Fur, Ink::Far, Ink::Mark, Ink::Spot, Ink::Pale];
        for (x, rx) in [(2.6, 3.9), (8.2, 3.5)] {
            g.fill_on(m, &Shape::Ellipse(x, 5.6, rx, 3.1), Ink::Pale, anywhere);
        }
        g.fill_on(m, &Shape::Ellipse(5.4, 7.4, 3.2, 2.4), Ink::Pale, anywhere);
        if blush > 0.3 {
            for x in [-3.6, 12.2] {
                g.fill_on(m, &Shape::Ellipse(x, 4.4, 2.3 * blush, 1.4 * blush), Ink::Heart, anywhere);
            }
        }
        for (x, k, inner) in [(0.2, 1.0, 1.0), (9.8 + 0.6 * front, lerp(0.9, 1.0, front), -1.0)] {
            self.eye(g, m, (x, -0.8), k, inner * slant, n);
        }
        // Whiskers, two a side.
        for (from, to) in [((-2.0, 5.0), (-9.5, 3.8)), ((-2.0, 6.6), (-9.0, 7.8)), ((11.5, 5.0), (17.5, 3.6)), ((11.5, 6.6), (17.0, 7.8))] {
            g.fill(m, &line(&[from, to], 0.85), Ink::Outline);
        }
        g.fill(m, &Shape::Poly(vec![(3.7, 2.5), (7.1, 2.5), (5.4, 4.7)]), Ink::Nose);
        if mouth > 0.15 {
            let deep = 3.6 * mouth;
            g.fill(m, &Shape::Ellipse(5.4, 6.0 + deep * 0.5, 1.6 + mouth * 1.3, 0.8 + deep * 0.6), Ink::Outline);
            g.fill_on(m, &Shape::Ellipse(5.4, 6.4 + deep * 0.85, 1.2 + mouth, deep * 0.45), Ink::Nose, &[Ink::Outline]);
            // Cross or yawning, its teeth show.
            if mouth > 0.6 {
                for x in [3.9, 6.9] {
                    g.fill_on(m, &Shape::Poly(vec![(x - 0.9, 5.0), (x + 0.9, 5.0), (x, 7.4)]), Ink::Light, &[Ink::Outline]);
                }
            }
        }
        // The two curves under the nose: up when all is well, flat when not.
        let curl = if slant.abs() > 0.6 { 0.6 } else { 1.7 };
        for x in [3.4, 7.4] {
            let smile = (0..=8).map(|i| PI * f64::from(i) / 8.0).map(|a| (x + 2.0 * a.cos(), 5.2 + curl * a.sin())).collect::<Vec<_>>();
            g.fill(m, &Shape::Stroke(smile, 0.45), Ink::Outline);
        }
    }

    /// One eye at (x, y), `k` its size. Its lid shuts it from above
    /// along a line that leans by `slant`.
    fn eye(&self, g: &mut Grid, m: &Af, (x, y): (f64, f64), k: f64, slant: f64, n: f64) {
        let pupil = self.pose.pupil;
        // Shut for a moment, in a blink.
        let lid = if n - self.bl < 150.0 { 1.0 } else { self.pose.lid };
        if lid > 0.86 {
            let shut = if self.st == St::Happy || self.act.is_some_and(|(act, _)| matches!(act, Act::Purr | Act::Hop | Act::Knead)) { arc(x, y + 1.6, 3.0 * k, 3.5, 5.9) } else { arc(x, y - 0.8, 3.0 * k, 0.35, 2.8) };
            g.fill(m, &Shape::Stroke(shut, 0.75), Ink::Outline);
            return;
        }
        let (rx, ry) = (3.3 * k, 3.9 * k);
        let top = |at: f64, rise: f64| y - ry - rise + lid * 2.0 * ry + slant * 0.55 * (at - x);
        let cut = |cx: f64, cy: f64, rx: f64, ry: f64, rise: f64| {
            let round = (0..24).map(|i| PI * f64::from(i) / 12.0).map(|a| (cx + rx * a.cos(), cy + ry * a.sin()));
            Shape::Poly(round.map(|(x, y)| (x, y.max(top(x, rise)))).collect())
        };
        g.fill(m, &cut(x, y, rx + 1.0, ry + 1.0, 1.0), Ink::Outline);
        g.fill(m, &cut(x, y, rx, ry, 0.0), Ink::Eye);
        // The pupil looks where the pointer is: ahead and up, or straight on.
        let up = self.act.is_some_and(|(act, _)| act == Act::LookUp);
        let seen = if up { Some((0.7, -1.4)) } else { None };
        let seen = seen.unwrap_or_else(|| self.cx.map_or((0.0, 0.0), |cx| (((cx - self.x).abs() / 90.0).min(1.0) * 0.9, cl(self.up * 2.4, -1.4, 0.8))));
        // Straight at the person, it looks at nothing else.
        let ahead = 1.0 - self.pose.front;
        let (px, py) = (x + seen.0 * k * ahead, y + seen.1 * k * ahead);
        g.fill_on(m, &cut(px, py, lerp(0.8, 2.5, pupil) * k, lerp(3.0, 3.1, pupil) * k, 0.0), Ink::Pupil, &[Ink::Eye]);
        g.fill_on(m, &cut(px + 0.9 * k, py - 1.3 * k, 1.05 * k, 1.05 * k, 0.0), Ink::Light, &[Ink::Eye, Ink::Pupil]);
        if pupil > 0.75 {
            g.fill_on(m, &cut(px - 0.9 * k, py + 1.2 * k, 0.65 * k, 0.65 * k, 0.0), Ink::Light, &[Ink::Eye, Ink::Pupil]);
        }
    }

    /// What it wears round its neck, in head coordinates, under the head.
    fn worn(&self, pen: &mut Pen, m: &Af) {
        let neck = |pen: &mut Pen, w: f64| pen.seg(m, (-7.0, 8.5), (9.0, 9.5), w, Ink::Wear, Some((2.0, 15.5)));
        match self.who.looks.wears {
            Wears::Nothing => {}
            Wears::Collar => {
                neck(pen, 2.8);
                pen.ell(m, 4.0, 15.0, 2.3, 2.3, Ink::Light);
            }
            Wears::Scarf => {
                pen.seg(m, (-4.0, 12.0), (-8.0 - self.vx / 60.0, 23.0), 5.0, Ink::Wear, None);
                neck(pen, 5.5);
            }
            Wears::Bow => {
                for way in [-1.0, 1.0] {
                    let wing = vec![(4.0, 14.5), (4.0 + way * 7.5, 10.5), (4.0 + way * 7.5, 18.5)];
                    if pen.fill {
                        pen.g.fill(m, &Shape::Poly(wing), Ink::Wear);
                    } else {
                        let ring = vec![wing[0], wing[1], wing[2], wing[0]];
                        pen.g.fill(m, &Shape::Stroke(ring, 1.6), Ink::Outline);
                    }
                }
                if pen.fill {
                    pen.g.fill(m, &Shape::Ellipse(4.0, 14.5, 2.6, 2.8), Ink::Outline);
                    pen.g.fill(m, &Shape::Ellipse(4.0, 14.5, 1.6, 1.8), Ink::Wear);
                }
            }
        }
    }

    /// The whole cat: both passes, under `m` (its own transform).
    fn body(&self, g: &mut Grid, m: &Af, n: f64) {
        let (s, c, vx, vy) = (self.s, self.c, self.vx, self.vy);
        let run = self.st == St::Run;
        let air = self.st == St::Air;
        let stk = self.st == St::Stalk;
        let sl = self.st == St::Sleep;
        let sp = vx.abs();
        let a = (3.0 + sp / 60.0).min(8.0);
        // In the air: fl falling (0-1), tk tucked (1 at the top of the arc).
        let fl = if air && vy < 0.0 { cl(-vy / 900.0, 0.0, 1.0) } else { 0.0 };
        let tk = if air { cl(1.0 - vy.abs() / 650.0, 0.0, 1.0) } else { 0.0 };
        let hx = lerp(-12.0, -7.0, s) - c * 2.0;
        let mut hy = lerp(-17.0, -9.0, s) + c * 6.0;
        let sx = lerp(11.0, 5.0, s);
        let mut sy = lerp(-18.0, -27.0, s) + c * 9.0;
        let p = if air { cl(-vy / 1e3, -0.6, 0.4) } else { 0.0 };
        if stk {
            hy -= 3.0 + (n / 55.0).sin() * 1.5;
        }
        if run {
            let b = self.ph.sin().abs() * sp / 150.0;
            hy -= b;
            sy -= b;
        }
        hy -= p * 11.0;
        sy += p * 11.0;
        // Landing follow-through: a damped bounce through the tail and head.
        let fa = n - self.lf;
        let ft = if fa < 900.0 { (-fa / 260.0).exp() * (fa / 70.0).sin() } else { 0.0 };
        let ph = self.ph;
        let foot = |bx: f64, i: f64| {
            if run { (bx - a * (ph + i * PI).cos(), -(3.0 + sp / 90.0) * (ph + i * PI).sin().max(0.0)) } else { (bx, 0.0) }
        };
        let (mut ff, mut fnn, mut bf, mut bn) = (foot(sx + 1.0, 0.0), foot(sx + 4.0, 1.0), foot(hx - 2.0, 1.0), foot(hx + 1.0, 0.0));
        if air {
            let look = -(self.f - self.cy - self.y - 34.0);
            let look = if look == 0.0 || look.is_nan() { -1.0 } else { look };
            let r = lerp(cl(look.atan2((self.cx.unwrap_or(0.0) - self.x).abs()), -1.5, -0.6), 0.9, fl);
            ff = (sx + 1.0 + (r + 0.3).cos() * 22.0, sy + (r + 0.3).sin() * 22.0);
            fnn = (sx + 3.0 + r.cos() * 24.0, sy + r.sin() * 24.0);
            bf = (lerp(lerp(hx - 10.0, hx - 2.0, fl), hx + 6.0, tk * 0.8), lerp(lerp(hy + 11.0, 0.0, fl), hy + 6.0, tk * 0.8));
            bn = (bf.0 + 3.0, bf.1);
        }
        // A stretch: chest down, paws out in front, hindquarters up.
        let Pose { bow, paw, front, wave, knead, .. } = self.pose;
        sy += bow * 9.0;
        hy -= bow * 2.0;
        ff.0 += bow * 9.0;
        fnn.0 += bow * 10.0;
        let looks = &self.who.looks;
        let (thick, big) = match looks.build {
            Build::Slim => (16.0, 1.0),
            Build::Round => (20.5, 1.08),
            Build::Fluffy => (19.5, 1.06),
        };
        let (airf, stkf, slf) = (f64::from(u8::from(air)), f64::from(u8::from(stk)), f64::from(u8::from(sl)));
        let hdx = sx + lerp(7.0, 4.0, s) + c * 3.0 + airf * 6.0;
        let hdy = sy + lerp(-10.0, -12.0, s) + c * 4.0 + airf * 3.0 - slf * 2.0;
        // A paw to its face, washing: it goes up and down.
        if !air {
            let up = (hdx + 6.0, hdy + 9.0 + (n / 110.0).sin() * 2.5);
            fnn = (lerp(fnn.0, up.0, paw), lerp(fnn.1, up.1, paw));
        }
        // Treading: one front paw, then the other.
        let tread = (n / 120.0).sin();
        ff = (ff.0 + knead * 6.0, ff.1 - knead * 10.0 * tread.max(0.0));
        fnn = (fnn.0 + knead, fnn.1 - knead * 10.0 * (-tread).max(0.0));
        // Beckoning: a paw up beside its head, bending at the top.
        let bend = (n / 95.0).sin();
        fnn = (lerp(fnn.0, hdx + 17.0 + bend * 1.5, wave), lerp(fnn.1, hdy - 5.0 + bend * 4.0, wave));
        let cross = f64::from(u8::from(self.st == St::Huff));
        let swish = n - self.sh;
        let sw = if swish < 2400.0 { (swish / 2400.0 * PI).sin() } else { 0.0 } + stkf * 0.5 + cross;
        let tw = (n / if stk || cross > 0.0 { 90.0 } else { 260.0 }).sin() * sw;
        // Spine: arched over the jump (most at the top), a little in a crouch.
        let ar = if air { 5.0 + 9.0 * tk } else { c * 3.0 };
        let (mx, my) = ((hx + sx) / 2.0, (hy + sy) / 2.0 - ar);
        let head = m.translate(hdx, hdy - ft * 1.5).rotate(self.up).scale(big, big);
        let up = match looks.ears {
            Ears::Folded => self.ear * 0.15 - 0.5,
            _ => self.ear,
        };
        let (near_ear, far_ear, tail_ink) = match looks.coat {
            Coat::Points => (Ink::Mark, Ink::Mark, Ink::Mark),
            Coat::Patches => (Ink::Mark, Ink::Spot, Ink::Spot),
            _ => (Ink::Fur, Ink::Far, Ink::Far),
        };
        for pass in [false, true] {
            let mut pen = Pen { g: &mut *g, fill: pass };
            let leg = |pen: &mut Pen, tx: f64, ty: f64, f: (f64, f64), hind: bool, col: Ink| {
                let q = hind.then(|| (tx - 7.0 - c * 4.0 - tk * 3.0, (ty + f.1) / 2.0 + 2.0 - tk * 3.0));
                pen.seg(m, (tx, ty), f, 5.0, col, q);
                if !air {
                    pen.ell(m, f.0 + 1.6, f.1 - 0.6, 4.0, 2.7, col);
                }
                // Socks, or points.
                let sock = if looks.coat == Coat::Points { Ink::Mark } else { Ink::Pale };
                pen.mark(m, &Shape::Ellipse(f.0 + 1.6, f.1 - 0.4, 4.6, 3.4), sock, COAT);
                if air && !hind {
                    pen.ell(m, f.0, f.1, 3.5, 3.5, col);
                }
            };
            if !air {
                leg(&mut pen, sx, sy + 4.0, ff, false, Ink::Far);
            }
            if s < 0.5 {
                leg(&mut pen, hx, hy + 3.0, bf, true, Ink::Far);
            }
            let te = lerp(hx - 18.0, hx - 19.0, s) + tw * 7.0 - slf * 4.0 + if air { -vx / 60.0 } else { 0.0 };
            let tv = if sl { -2.0 } else { lerp(if run || air { hy - 9.0 - p * 6.0 } else { hy - 20.0 }, -19.0 - sw * 3.0, s) + tw * 3.0 - ft * 6.0 };
            // The tail, from its root over its bend to its tip.
            let (root, bend) = ((hx - 7.0, hy - 1.0 + s * 5.0), (lerp(hx - 18.0, hx - 22.0, s) - tw * 3.0, lerp(hy - 4.0, 0.0, s) + ft * 3.0));
            match looks.tail {
                Tail::Long => pen.seg(m, root, (te, tv), 4.8, tail_ink, Some(bend)),
                Tail::Bob => {
                    let tip = (root.0 - 5.0 + tw * 2.0, root.1 - 5.0 - sw);
                    pen.seg(m, root, tip, 7.0, tail_ink, None);
                }
                Tail::Plume => {
                    pen.seg(m, root, (te, tv), 8.5, tail_ink, Some(bend));
                    let (at, _) = along(root, bend, (te, tv), 0.72);
                    pen.ell(m, at.0, at.1, 6.5, 6.0, tail_ink);
                }
            }
            if looks.coat == Coat::Tabby && looks.tail != Tail::Bob {
                for t in [0.3, 0.52, 0.74, 0.96] {
                    let (at, up) = along(root, bend, (te, tv), t);
                    let ring = vec![(at.0 + up.0 * 6.0, at.1 + up.1 * 6.0), (at.0 - up.0 * 6.0, at.1 - up.1 * 6.0)];
                    pen.mark(m, &Shape::Stroke(ring, 1.3), Ink::Mark, &[Ink::Far]);
                }
            }
            // Its face to the person, they drop to either side.
            pen.ear(&head, (0.62, lerp(-1.0, 1.0, front)), up, far_ear, looks.ears == Ears::Tufted);
            pen.seg(m, (hx, hy), (sx, sy), thick - c * 1.5, Ink::Fur, Some((mx, my)));
            if s >= 0.5 || c > 0.5 {
                pen.ell(m, hx, hy - 1.0, 2.0 + thick / 2.0, 8.5, Ink::Fur);
                pen.seg(m, (hx + 2.0, -2.5), (hx + 10.0, -2.5), 5.0, Ink::Fur, None);
            } else {
                leg(&mut pen, hx, hy + 3.0, bn, true, Ink::Fur);
            }
            if looks.build == Build::Fluffy {
                // Its ruff, in locks.
                for (x, y) in [(-3.0, 8.0), (1.5, 11.0), (6.0, 9.5), (9.0, 5.0)] {
                    pen.seg(m, (sx + x * 0.6, sy + y * 0.5), (sx + x, sy + y), 5.0, Ink::Fur, None);
                }
            }
            match looks.coat {
                Coat::Tabby => {
                    for t in [0.08, 0.34, 0.6, 0.86] {
                        let (at, up) = along((hx, hy), (mx, my), (sx, sy), t);
                        let stripe = vec![(at.0 + up.0 * 12.0, at.1 + up.1 * 12.0), (at.0 + up.0 * 2.0, at.1 + up.1 * 2.0)];
                        pen.mark(m, &Shape::Stroke(stripe, 1.35), Ink::Mark, &[Ink::Fur]);
                    }
                }
                Coat::Patches => {
                    pen.mark(m, &Shape::Ellipse(hx - 3.0, hy - 3.0, 8.0, 7.0), Ink::Spot, &[Ink::Fur]);
                    pen.mark(m, &Shape::Ellipse(mx + 2.0, my - 6.0, 6.0, 6.5), Ink::Mark, &[Ink::Fur]);
                }
                _ => {}
            }
            // Its chest, and down its front when it sits.
            pen.mark(m, &Shape::Ellipse(sx + 5.0, sy + lerp(6.0, 9.0, s), 6.0, lerp(5.0, 10.0, s)), Ink::Pale, &[Ink::Fur, Ink::Mark, Ink::Spot]);
            let near = |pen: &mut Pen| {
                if air {
                    leg(pen, sx + 1.0, sy, ff, false, Ink::Far);
                    leg(pen, sx + 3.0, sy, fnn, false, Ink::Fur);
                } else {
                    leg(pen, sx + 2.0, sy + 4.0, fnn, false, Ink::Fur);
                }
            };
            // Washing, the paw is in front of its face.
            let washes = paw > 0.5 || wave > 0.5;
            if !washes {
                near(&mut pen);
            }
            self.worn(&mut pen, &head);
            pen.ell(&head, 0.8, 0.0, 13.6, 11.2, Ink::Fur);
            pen.ell(&head, lerp(4.6, 0.8, front), 3.6, lerp(8.6, 10.5, front), 6.8, Ink::Fur);
            if looks.build == Build::Fluffy {
                for (from, to) in [((-9.0, 3.0), (-15.0, 5.5)), ((-8.0, 6.0), (-12.5, 10.0))] {
                    pen.seg(&head, from, to, 3.6, Ink::Fur, None);
                }
            }
            pen.ear(&head, (-0.5, -1.0), up, near_ear, looks.ears == Ears::Tufted);
            if pass {
                self.face(pen.g, &head, n);
            }
            if washes {
                near(&mut pen);
            }
        }
    }
}

/// `mark` over it, `#` one px, its middle and its lower edge at `at`;
/// `ringed` in the outline's colour, to be read on any page.
fn sign_over(mark: &[&str], at: (f64, f64), ringed: bool, draws: &mut Vec<Draw>) {
    let (across, down) = (mark[0].len() as i64, mark.len() as i64);
    let is_on = |x: i64, y: i64| (0..across).contains(&x) && (0..down).contains(&y) && mark[y as usize].as_bytes()[x as usize] == b'#';
    let near = |x: i64, y: i64| (-1..=1).any(|dy| (-1..=1).any(|dx| is_on(x + dx, y + dy)));
    let left = jround(at.0 - across as f64 / 2.0);
    let mut g = Grid::new(left - 1.0, at.1 - down as f64 - 1.0, left + across as f64 + 1.0, at.1 + 1.0);
    let cells = (-1..=down).flat_map(|y| (-1..=across).map(move |x| (x, y)));
    g.inks = cells
        .map(|(x, y)| match (is_on(x, y), ringed && near(x, y)) {
            (true, _) => Some(Ink::Eye),
            (false, true) => Some(Ink::Outline),
            (false, false) => None,
        })
        .collect();
    g.runs(1.0, draws);
}

/// What it sees, in its own measure: a cat twice the size lives in a window
/// half as wide. So one body and one set of constants serve every size.
fn measured(sees: Inputs, size: f64) -> Inputs {
    let by = |px: f32| (f64::from(px) / size) as f32;
    let pointer = sees.pointer.map(|pointer| Pointer { x: by(pointer.x), y: by(pointer.y), ..pointer });
    Inputs { width: by(sees.width), height: by(sees.height), pointer, ..sees }
}

/// The cat: what it was doing the last time it was told what it sees, and
/// what it saw then.
#[derive(Clone, Debug, PartialEq)]
pub struct Cat {
    sim: Sim,
    sees: Inputs,
}

impl Cat {
    /// A cat in the middle of the floor, at `t` seconds.
    pub fn new(who: Character, sees: Inputs, t: f64) -> Cat {
        let seen = measured(sees, who.looks.size);
        Cat { sim: Sim::new(who, &seen, t * 1e3), sees: seen }
    }

    /// It lives up to `t`, and from then on sees `new`. Called often with
    /// nothing changed, it only moves on.
    pub fn see(&mut self, new: Inputs, t: f64) {
        let (n, old) = (t * 1e3, self.sees);
        let new = measured(new, self.sim.who.looks.size);
        self.sim.advance(n);
        if (new.width, new.height) != (old.width, old.height) {
            self.sim.size(&new, n);
        }
        if new.reactions != old.reactions {
            self.sim.lets(new.reactions, n);
        }
        if new.saving != old.saving {
            self.sim.saving = new.saving;
            // What it waits for next is another thing now.
            if self.sim.st != St::Sleep {
                self.sim.kick(n);
            }
        }
        if new.still != old.still {
            self.sim.set_reduce(new.still, n);
        }
        if let Some(pointer) = new.pointer.filter(|_| new.pointer != old.pointer) {
            self.sim.pointer(old.pointer, pointer, n);
        }
        self.sees = new;
    }

    /// Told `event` at `t`.
    pub fn hear(&mut self, event: Event, t: f64) {
        self.sim.advance(t * 1e3);
        self.sim.hear(event, t * 1e3);
    }

    /// From now on it is `who`, where it is: its file was changed, or
    /// another cat was picked.
    pub fn becomes(&mut self, who: Character, t: f64) {
        self.sim.advance(t * 1e3);
        self.sim.x *= self.sim.who.looks.size / who.looks.size;
        self.sim.who = who;
        self.sim.lets(self.sim.hears, t * 1e3);
    }

    /// The picture at `t`, no earlier than it last saw something.
    pub fn frame(&self, t: f64) -> Frame {
        let n = t * 1e3;
        let mut sim = self.sim.clone();
        sim.advance(n);
        let z0 = sim.who.looks.size;
        // Its feet stand 1 px over the bottom, at any size.
        let (ox, oy) = (jround(sim.x * z0), jround((sim.f + 1.0 - sim.y) * z0 - 1.0));
        let mut draws = Vec::new();
        // Hearts: pop in, drift and wobble as they rise, fade.
        for hp in &sim.ps {
            let a = hp.t;
            let z = hp.k * if a < 0.12 { a / 0.12 * 1.3 } else if a < 0.24 { lerp(1.3, 1.0, (a - 0.12) / 0.12) } else { 1.0 };
            let (hx, hy) = (ox + (hp.x - sim.x + (a * 3.0 + hp.p).sin() * 7.0 * a) * z0, oy + (sim.y - hp.h) * z0);
            let m = Af::at(hx, hy).rotate((a * 6.0 + hp.p).sin() * 0.3).scale(z * z0, z * z0);
            let mut heart = arc(-2.5, 0.0, 2.5, PI, 0.0);
            heart.extend(arc(2.5, 0.0, 2.5, PI, 0.0));
            heart.push((0.0, 6.0));
            let mut g = Grid::new(hx - 12.0 * z0, hy - 12.0 * z0, hx + 12.0 * z0, hy + 12.0 * z0);
            g.fill(&m, &Shape::Poly(heart), Ink::Heart);
            g.runs(cl(1.6 - a * 1.2, 0.0, 1.0) as f32, &mut draws);
        }
        let beside = ox + 22.0 * sim.face * z0;
        if sim.st == St::Sleep {
            sign_over(&SNORE, (beside, jround(oy - 50.0 * z0) + SNORE.len() as f64), false, &mut draws);
        } else if let Some(mark) = sim.act.and_then(|(act, _)| act.mark()) {
            sign_over(mark, (ox + 9.0 * sim.face * z0, jround(oy - (sim.y + OVER) * z0)), true, &mut draws);
        }
        let mut m = Af::at(ox, oy).scale(sim.face * (1.0 + sim.sq * 0.15) * z0, (1.0 - sim.sq * 0.2) * z0);
        if sim.st == St::Happy || sim.act.is_some_and(|(act, _)| act == Act::Purr) && !sim.reduce {
            m = m.rotate((n / 70.0).sin() * 0.07);
        }
        let mut g = Grid::new(ox - 80.0 * z0, oy - 100.0 * z0, ox + 80.0 * z0, oy + 30.0 * z0);
        // Holding still, no part of it goes by the clock.
        sim.body(&mut g, &m, if sim.reduce { sim.lt } else { n });
        g.runs(1.0, &mut draws);
        Frame { draws, colours: Vec::new(), next: sim.next(t) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A wide window: 1000 px, the floor at 601 (so the cat stands at 600).
    const WIDE: Inputs = Inputs { width: 1000.0, height: 601.0, still: false, saving: false, hour: 12.0, pointer: None, reactions: Reactions::All };
    const F: f32 = 600.0;

    fn start() -> Cat {
        Cat::new(Character::default(), WIDE, 0.0)
    }
    fn after(cat: &Cat, sees: Inputs, t: f64) -> Cat {
        let mut cat = cat.clone();
        cat.see(sees, t);
        cat
    }
    fn point(cat: &Cat, x: f32, y: f32, t: f64) -> Cat {
        let p = Pointer { x, y, inside: true, ..cat.sees.pointer.unwrap_or_default() };
        after(cat, Inputs { pointer: Some(p), ..cat.sees }, t)
    }
    fn click(cat: &Cat, t: f64) -> Cat {
        let p = cat.sees.pointer.expect("a pointer first");
        after(cat, Inputs { pointer: Some(Pointer { clicks: p.clicks + 1, ..p }), ..cat.sees }, t)
    }
    fn sim(cat: &Cat, t: f64) -> Sim {
        after(cat, cat.sees, t).sim
    }
    fn x(cat: &Cat, t: f64) -> f32 {
        sim(cat, t).x as f32
    }
    fn lift(cat: &Cat, t: f64) -> f32 {
        sim(cat, t).y as f32
    }
    fn hearts(cat: &Cat, t: f64) -> usize {
        sim(cat, t).ps.len()
    }
    /// Every tick from `a` to `b`, sampled between ticks.
    fn over(a: f64, b: f64) -> impl Iterator<Item = f64> {
        (0..).map(move |n| a + (n as f64 + 0.5) / 120.0).take_while(move |t| *t <= b)
    }
    fn peaks(live: &Cat, a: f64, b: f64) -> Vec<f32> {
        let mut l: Vec<f32> = over(a, b).map(|t| lift(live, t)).collect();
        l.dedup();
        l.windows(3).filter(|w| w[1] > 1.0 && w[1] >= w[0] && w[1] > w[2]).map(|w| w[1]).collect()
    }

    #[test]
    fn it_starts_in_the_middle_sitting_and_the_loop_parks() {
        let live = start();
        let f = live.frame(1.0);
        assert_eq!((x(&live, 1.0), lift(&live, 1.0)), (500.0, 0.0), "in the middle, on the floor");
        let wake = f.next.expect("a timer for a blink or a swish");
        assert!((2.5..=6.6).contains(&wake), "parked until the timer: {wake}");
        assert!([Ink::Fur, Ink::Outline, Ink::Far, Ink::Eye, Ink::Pupil, Ink::Nose].iter().all(|ink| f.draws.iter().any(|d| d.ink == *ink as usize)));
    }

    #[test]
    fn it_runs_to_the_pointer_eased_up_to_480_px_a_second_then_sits() {
        let live = start();
        // Quiet 1.5 s and more: a 260 ms beat to notice.
        let moved = point(&live, 900.0, 100.0, 3.0);
        assert_eq!(moved.frame(3.0).next, Some(3.0 + SLOW), "the loop wakes the moment it moves");
        assert_eq!(x(&moved, 3.25), 500.0, "a beat to notice first");
        let xs: Vec<f32> = over(3.0, 5.0).map(|t| x(&moved, t)).collect();
        let speeds: Vec<f32> = xs.windows(2).map(|w| (w[1] - w[0]) * 120.0).collect();
        let top = speeds.iter().copied().fold(0.0, f32::max);
        assert!(top > 400.0 && top <= 481.0, "up to 480 px/s: {top}");
        assert!(speeds.windows(2).any(|w| w[1] > w[0] + 1.0), "it speeds up (1500 px/s²)");
        assert!((x(&moved, 5.5) - 900.0).abs() < 2.5, "and stops under it: {}", x(&moved, 5.5));
        assert_ne!(moved.frame(8.0).next, Some(8.0), "then sits: parked");
        // The pointer is kept 24 px from the sides.
        let edge = point(&live, 3.0, 100.0, 0.5);
        assert!((x(&edge, 3.0) - 24.0).abs() < 2.5);
    }

    #[test]
    fn a_pointer_over_its_head_is_jumped_for_out_of_reach_it_misses_higher_each_time() {
        let live = start();
        // In reach: 100 px over the floor, nd = 100 - 44 = 56; the arc tops
        // out at nd + 4.
        let near = point(&live, 500.0, F - 100.0, 0.5);
        assert_eq!(lift(&near, 0.7), 0.0, "a 230 ms crouch first");
        let p = peaks(&near, 0.5, 2.0);
        assert!(!p.is_empty() && (p[0] - 60.0).abs() < 3.5, "up to it (less a step of the arc): {p:?}");
        // Out of reach (300 px): three tries, 70, 110, 150 px of reach (+4).
        let high = point(&live, 500.0, F - 300.0, 0.5);
        let p = peaks(&high, 0.5, 8.0);
        assert_eq!(p.len(), 3, "three tries: {p:?}");
        for (got, want) in p.iter().zip([74.0, 114.0, 154.0]) {
            assert!(*got <= want && *got > want - 5.0, "each higher (less a step of the arc): {p:?}");
        }
    }

    #[test]
    fn held_still_in_reach_it_stalks_then_pounces_and_catches_it() {
        let live = point(&start(), 500.0, F - 100.0, 0.5);
        // The first jump (a fresh aim), then on the ground it stalks: low, wiggling.
        assert!(over(1.6, 3.0).all(|t| lift(&live, t) == 0.0));
        assert_ne!(live.frame(2.0).draws, live.frame(2.05).draws, "wiggling");
        // 2.6 s after the pointer stopped: the pounce, and hearts at its top.
        let p = peaks(&live, 3.0, 4.5);
        assert_eq!(p.len(), 1, "one pounce: {p:?}");
        assert!(over(3.0, 4.5).any(|t| hearts(&live, t) >= 8), "caught: a burst of hearts");
        assert!(peaks(&live, 4.5, 15.0).is_empty(), "caught: it does not pounce again");
    }

    #[test]
    fn a_click_on_it_purrs_hearts_elsewhere_it_is_an_aim() {
        let on = point(&start(), 500.0, F - 20.0, 0.2);
        let pat = click(&on, 1.0);
        assert!(over(1.0, 1.3).any(|t| hearts(&pat, t) > 0), "hearts at once");
        assert!(hearts(&pat, 1.8) >= 3, "more as it purrs: {}", hearts(&pat, 1.8));
        assert_eq!(hearts(&pat, 4.0), 0, "then they fade");
        let far = click(&point(&on, 800.0, 100.0, 0.5), 0.6);
        assert_eq!(hearts(&far, 1.0), 0);
    }

    #[test]
    fn left_alone_it_sleeps_and_any_move_wakes_it() {
        let live = point(&start(), 520.0, 100.0, 0.5);
        let asleep = live.frame(40.0);
        assert_eq!(asleep.next, None, "asleep: parked");
        assert!(asleep.draws.iter().any(|d| d.ink == Ink::Eye as usize && d.y < F - 36.0), "the z z");
        assert_eq!(asleep, live.frame(4000.0), "and stays asleep");
        let woke = point(&live, 900.0, 100.0, 50.0);
        assert_eq!(woke.frame(50.0).next, Some(50.0 + SLOW), "a move anywhere wakes it");
        assert_eq!(x(&woke, 50.25), x(&live, 40.0), "after a beat");
        assert!((x(&woke, 53.0) - 900.0).abs() < 2.5, "then it runs to it");
    }

    #[test]
    fn its_file_says_how_fast_and_how_sleepy() {
        let slow = Habits { speed: 100.0, naps_after: 5.0, ..Habits::default() };
        let live = point(&Cat::new(Character { habits: slow, ..Character::default() }, WIDE, 0.0), 900.0, 100.0, 0.5);
        assert!(x(&live, 2.5) < 750.0, "100 px a second at most: {}", x(&live, 2.5));
        assert_eq!(live.frame(25.0).next, None, "asleep long before 20 s after it sat");
    }

    #[test]
    fn leaving_through_a_side_sends_it_to_that_edge() {
        let live = point(&start(), 300.0, 300.0, 0.5);
        // It left fast: the last position heard is 10 px from the left side.
        let p = live.sees.pointer.unwrap();
        let out = after(&live, Inputs { pointer: Some(Pointer { x: 10.0, inside: false, ..p }), ..live.sees }, 0.6);
        assert!((x(&out, 4.0) - 24.0).abs() < 2.5, "to the edge, 24 px in: {}", x(&out, 4.0));
        assert!((x(&live, 4.0) - 300.0).abs() < 2.5, "staying in, it stays under the pointer");
    }

    #[test]
    fn motion_0_sits_and_only_turns_its_head() {
        let still = Cat::new(Character::default(), Inputs { still: true, ..WIDE }, 0.0);
        let looked = point(&still, 100.0, 300.0, 1.0);
        assert_eq!((x(&looked, 2.0), lift(&looked, 2.0)), (x(&still, 2.0), lift(&still, 2.0)), "it does not move");
        assert_ne!(looked.frame(2.0).draws, still.frame(2.0).draws, "it turns to look");
        assert_eq!(looked.frame(2.0).next, None, "and the loop parks");
        assert_eq!(hearts(&click(&looked, 3.0), 3.5), 0, "no hearts");
    }

    #[test]
    fn a_resize_keeps_a_sleeping_cat_asleep_and_brings_a_lost_one_back() {
        let live = start();
        let wider = after(&live, Inputs { width: 1200.0, ..live.sees }, 100.0);
        assert_eq!(wider.frame(101.0).next, None);
        let narrow = after(&live, Inputs { width: 300.0, ..live.sees }, 100.0);
        assert_eq!(x(&narrow, 101.0), 150.0, "outside the window: back in the middle");
    }

    /// A cat of `habits`, its other ways as built in.
    fn with(habits: Habits) -> Cat {
        Cat::new(Character { habits, ..Character::default() }, WIDE, 0.0)
    }

    /// Run `cat` to `till` seconds, and say all it did of itself.
    fn watch(cat: &mut Cat, till: f64) -> Vec<Act> {
        let mut did: Vec<Act> = Vec::new();
        for i in 0..(till * 20.0) as u32 {
            cat.sim.advance(f64::from(i) * 50.0);
            if let Some((act, _)) = cat.sim.act && did.last() != Some(&act) {
                did.push(act);
            }
        }
        did
    }

    #[test]
    fn left_alone_it_does_what_its_file_lists_and_nothing_else() {
        let mut plain = with(Habits { naps_after: 600.0, ..Habits::default() });
        assert_eq!(watch(&mut plain, 120.0), []);
        let mut busy = with(Habits { naps_after: 600.0, acts: vec![Act::Wash, Act::Loaf], ..Habits::default() });
        let did = watch(&mut busy, 120.0);
        assert!(did.contains(&Act::Wash) && did.contains(&Act::Loaf), "{did:?}");
        assert!(did.iter().all(|act| [Act::Wash, Act::Loaf].contains(act)), "{did:?}");
    }

    #[test]
    fn some_huff_at_a_click_before_they_purr() {
        let state = |clicked: Clicked, clicks: u32| {
            let mut cat = with(Habits { clicked, ..Habits::default() });
            for _ in 0..clicks {
                cat.sim.pet(100.0);
            }
            cat.sim.st
        };
        assert_eq!(state(Clicked::Purrs, 1), St::Happy);
        assert_eq!(state(Clicked::Huffs, 5), St::Huff);
        assert_eq!([1, 2, 3].map(|clicks| state(Clicked::HuffsFirst, clicks)), [St::Huff, St::Huff, St::Happy]);
    }

    #[test]
    fn a_large_cat_is_the_same_cat_drawn_larger() {
        let tall = |size: f64| {
            let looks = Looks { size, ..Looks::default() };
            let draws = Cat::new(Character { looks, ..Character::default() }, WIDE, 0.0).frame(0.0).draws;
            let top = draws.iter().map(|d| d.y).fold(f32::MAX, f32::min);
            WIDE.height - top
        };
        assert!((TALL - 12.0..=TALL).contains(&f64::from(tall(1.0))), "{}", tall(1.0));
        let ratio = tall(2.0) / tall(1.0);
        assert!((ratio - 2.0).abs() < 0.1, "{ratio}");
    }

    /// The shipped cat, at size 1, told `events` at 1 s.
    fn told(events: &[Event]) -> Cat {
        let pet = crate::pet::Pet::read("cat", crate::pet::shipped("cat").unwrap()).unwrap();
        let crate::pet::Kind::Cat(mut who) = pet.kind else { panic!("a cat") };
        who.looks.size = 1.0;
        let mut cat = Cat::new(who, WIDE, 0.0);
        events.iter().for_each(|event| cat.hear(*event, 1.0));
        cat
    }
    fn acts(cat: &Cat, t: f64) -> Option<Act> {
        let mut cat = cat.clone();
        cat.sim.advance(t * 1e3);
        cat.sim.act.map(|(act, _)| act)
    }

    #[test]
    fn it_looks_up_while_the_agent_thinks_and_hops_for_what_is_done() {
        let mut cat = told(&[Event::Thinking]);
        assert_eq!(acts(&cat, 20.0), Some(Act::LookUp));
        // Held, it asks for a picture only for a blink now and then.
        let next = cat.frame(3.0).next.unwrap();
        assert!(next > 3.2, "nothing moves: {next}");
        cat.hear(Event::ItemDone, 20.0);
        assert_eq!([20.5, 22.0].map(|t| acts(&cat, t)), [Some(Act::Hop), Some(Act::LookUp)]);
        assert!(lift(&cat, 20.3) > 20.0 && lift(&cat, 22.0) == 0.0, "off the floor, and back on it");
        cat.hear(Event::Error, 30.0);
        assert_eq!([31.0, 35.0].map(|t| acts(&cat, t)), [Some(Act::EarsDown), None], "the request is over");
    }

    #[test]
    fn asleep_it_wakes_for_what_matters_and_for_nothing_less() {
        let mut cat = told(&[]);
        assert_eq!(cat.frame(200.0).next, None, "asleep");
        cat.hear(Event::ItemDone, 200.0);
        assert_eq!(cat.frame(201.0).next, None, "still asleep");
        cat.hear(Event::Waiting, 210.0);
        assert_eq!(acts(&cat, 211.0), Some(Act::Wave));
        assert_eq!(acts(&cat, 400.0), Some(Act::LookAtYou), "it waits with them, however long");
    }

    #[test]
    fn it_reacts_as_the_person_lets_it() {
        for (reactions, thinking, waiting) in [(Reactions::Few, None, Some(Act::Wave)), (Reactions::None, None, None)] {
            let mut cat = after(&told(&[]), Inputs { reactions, ..WIDE }, 1.0);
            cat.hear(Event::Thinking, 1.0);
            assert_eq!(acts(&cat, 1.5), thinking);
            cat.hear(Event::Waiting, 2.0);
            assert_eq!(acts(&cat, 2.5), waiting);
        }
    }

    #[test]
    fn with_motion_off_it_takes_the_pose_at_once_and_holds_it() {
        let mut cat = after(&told(&[]), Inputs { still: true, ..WIDE }, 1.0);
        cat.hear(Event::ItemDone, 2.0);
        let shown = cat.frame(2.05);
        assert_eq!((lift(&cat, 2.05), &shown.draws), (0.0, &cat.frame(2.5).draws), "no hop, and not a px moves");
        cat.hear(Event::Waiting, 10.0);
        assert!(cat.frame(11.0).next.is_none_or(|next| next > 600.0), "one picture, then none");
    }

    #[test]
    fn a_changed_file_is_taken_up_where_it_is() {
        let mut cat = point(&told(&[]), 900.0, 100.0, 3.0);
        let mut slow = cat.sim.who.clone();
        slow.hooks = Hooks::default();
        cat.becomes(slow, 6.0);
        assert!((x(&cat, 6.0) - 900.0).abs() < 4.0, "not back in the middle");
        cat.hear(Event::Waiting, 7.0);
        assert_eq!(acts(&cat, 8.0), None, "its hooks are gone with the old file");
    }

    #[test]
    fn coming_near_is_told_once_and_going_away_too() {
        let mut cat = told(&[]);
        cat.sim.who.hooks = Hooks(vec![super::super::hooks::read(Event::PointerNear, "tilt for 2s", |_| Ok(Act::Tilt)).unwrap().unwrap()]);
        cat.becomes(cat.sim.who.clone(), 1.0);
        let near = point(&cat, 540.0, 560.0, 2.0);
        assert_eq!(x(&near, 2.4), 500.0, "it stops for it");
        assert_eq!(acts(&near, 2.4), Some(Act::Tilt));
        let away = point(&near, 900.0, 560.0, 5.0);
        assert_ne!(acts(&away, 7.0), Some(Act::Tilt));
        assert_eq!(acts(&point(&away, 860.0, 560.0, 8.0), 8.4), Some(Act::Tilt), "and again, near again");
    }

    /// A row's first and last step are worked out, not looked for: they are
    /// the ones a look at every step finds.
    #[test]
    fn a_shapes_row_is_what_looking_at_each_step_finds() {
        let near = |(x, y): (f64, f64), (u, v): (f64, f64)| (x - u).hypot(y - v);
        let (from, to) = ((-3.0, 1.0), (5.0, 4.0));
        let stroke = |at: (f64, f64)| {
            let on = cl(((at.0 - from.0) * 8.0 + (at.1 - from.1) * 3.0) / 73.0, 0.0, 1.0);
            near(at, (from.0 + on * 8.0, from.1 + on * 3.0)) <= 2.0
        };
        let ellipse = |(x, y): (f64, f64)| (x / 4.0).powi(2) + (y / 2.0).powi(2) <= 1.0;
        let shapes: [(Shape, &dyn Fn((f64, f64)) -> bool); 2] = [(Shape::Stroke(vec![from, to], 2.0), &stroke), (Shape::Ellipse(0.0, 0.0, 4.0, 2.0), &ellipse)];
        for (shape, inside) in shapes {
            for (row, by) in (-60..60).flat_map(|row| [(row, (0.11, 0.0)), (row, (0.09, 0.05)), (row, (0.0, 0.1))]) {
                let at = (-9.0, f64::from(row) * 0.13);
                let looked: Vec<i32> = (0..200).filter(|step| inside((at.0 + f64::from(*step) * by.0, at.1 + f64::from(*step) * by.1))).collect();
                let found: Vec<i32> = shape.along(at, by).map_or(Vec::new(), |(first, last)| (0..200).filter(|step| (first..=last).contains(&f64::from(*step))).collect());
                assert_eq!(found, looked, "row {row} by {by:?}");
            }
        }
    }
}
