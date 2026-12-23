//! The picked pet, living (`dry_core::pet` has its life). Here it is told
//! what it sees, in the place the view gives it, and painted in its
//! colours, the theme's where its file says so. It takes no click: what
//! lies over it has them first, and it only listens.
//!
//! It asks for a picture only when its own next one is due: the land goes by
//! at its pace, a sitting cat waits for its next blink, and a sleeping one
//! asks for nothing until the pointer moves.
//!
//! A pet whose file has hooks listens to what happens in the app
//! (`events.rs`) for as long as it is the picked one, and the person lets
//! pets react; then it is let go of, and nothing is told.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use chrono::Timelike as _;
use dry_core::Event;
use dry_core::pet::{Alive, Draw, Inputs, Pet, Pointer, Reactions};
use gpui::{
    Bounds, Context, DispatchPhase, Global, HitboxBehavior, IntoElement, MouseDownEvent, MouseExitEvent, MouseMoveEvent, Pixels, Point, Render, Styled, Task, Window, canvas, fill, point, px, size,
};
use web_time::Instant;

use crate::bridge::{CurrentLook, hsla};
use crate::events::{self, Listening};

/// The pet the preferences pick; `None` for none.
pub struct CurrentPet(pub Option<Arc<Pet>>);

impl Global for CurrentPet {}

/// What the person lets it react to.
pub struct CurrentReactions(pub Reactions);

impl Global for CurrentReactions {}

/// The box in the window a pet lives in, when that is not its own canvas:
/// written by the page as it is laid out, read as the pet is painted.
pub type Place = Rc<Cell<Bounds<Pixels>>>;

/// The narrowest place it lives in, in px: the cat keeps 24 from each side.
const LEAST: Pixels = px(48.);

/// The most events kept for the next picture.
const MOST_TOLD: usize = 16;

/// A pet in its place. Its clock starts when it is first painted.
pub struct PetView {
    pet: Arc<Pet>,
    alive: Option<Alive>,
    /// The pet its file makes now, when that is not yet the one alive.
    becomes: Option<Arc<Pet>>,
    /// What it was told since its last picture.
    told: Vec<Event>,
    /// Held while it listens to the app.
    listening: Option<Listening>,
    /// Where it lives, when the page says so.
    place: Option<Place>,
    /// Seconds are counted from here.
    began: Option<Instant>,
    /// The pointer, in the window, as last heard.
    pointer: Option<Pointer>,
    /// The lower corners of its lane, which are the canvas's own.
    pub round: Pixels,
    /// Waits for its next picture; a new one replaces it.
    wake: Option<Task<()>>,
}

impl Render for PetView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pet = cx.entity();
        let lives = self.place.clone();
        canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |bounds, place, window, cx| {
                let bounds = lives.map_or(bounds, |place| place.get());
                pet.update(cx, |pet, cx| pet.paint(bounds, window, cx));
                // Heard on the way down, before anything on the page can
                // stop it.
                let hears = pet.clone();
                window.on_mouse_event(move |moved: &MouseMoveEvent, phase, _, cx| hears.update(cx, |pet, cx| pet.hear(moved.position, true, false, phase, cx)));
                let hears = pet.clone();
                window.on_mouse_event(move |pressed: &MouseDownEvent, phase, window, cx| {
                    hears.update(cx, |pet, cx| {
                        // A menu may lie over the lane: a click on it is
                        // the menu's alone.
                        let clicked = pet.pet.lane().is_none() || place.is_hovered_at(pressed.position, window);
                        pet.hear(pressed.position, true, clicked, phase, cx);
                    });
                });
                let hears = pet.clone();
                window.on_mouse_event(move |left: &MouseExitEvent, phase, _, cx| hears.update(cx, |pet, cx| pet.hear(left.position, false, false, phase, cx)));
            },
        )
        .size_full()
    }
}

impl PetView {
    /// `place`: where it lives, for one with no lane.
    pub fn new(pet: Arc<Pet>, place: Option<Place>) -> PetView {
        PetView { pet, alive: None, becomes: None, told: Vec::new(), listening: None, place, began: None, pointer: None, round: px(0.), wake: None }
    }

    /// From now on it is `pet`: its file was changed, or another was picked.
    pub fn become_pet(&mut self, pet: Arc<Pet>) {
        // The same again (each reload reads its file) changes nothing.
        if self.pet != pet {
            self.becomes = Some(pet.clone());
        }
        self.pet = pet;
    }

    /// Listen to the app, or stop, as the pet's hooks and the person say.
    pub fn attach(&mut self, reactions: Reactions, cx: &mut Context<Self>) {
        let wants = self.pet.has_hooks() && reactions != Reactions::None;
        if wants == self.listening.is_some() {
            return;
        }
        // (`WeakEntity`: a pet that is gone hears nothing.)
        let pet = cx.weak_entity();
        self.listening = wants.then(|| {
            events::listen(cx, move |event, cx| {
                pet.update(cx, |pet, cx| pet.told(event, cx)).ok();
            })
        });
    }

    /// Told `event`: taken in at the next picture. One the pet has no hook
    /// for asks for none.
    fn told(&mut self, event: Event, cx: &mut Context<Self>) {
        let reactions = cx.global::<CurrentReactions>().0;
        if reactions.hears(event) && self.pet.heeds(event) {
            // Nothing is painted while the window is hidden: only the last
            // it was told matter by then.
            if self.told.len() == MOST_TOLD {
                self.told.remove(0);
            }
            self.told.push(event);
            cx.notify();
        }
    }

    pub fn pet(&self) -> &Arc<Pet> {
        &self.pet
    }

    /// The pointer is at `at` in the window: inside it, or just gone.
    fn hear(&mut self, at: Point<Pixels>, inside: bool, pressed: bool, phase: DispatchPhase, cx: &mut Context<Self>) {
        if phase != DispatchPhase::Capture {
            return;
        }
        let clicks = self.pointer.map_or(0, |pointer| pointer.clicks) + u32::from(pressed);
        let heard = Some(Pointer { x: at.x.into(), y: at.y.into(), clicks, inside });
        if self.pointer != heard {
            self.pointer = heard;
            cx.notify();
        }
    }

    /// Tell the pet what it sees now, paint it in `bounds`, and come back
    /// when its picture next changes.
    fn paint(&mut self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        // A window opens with no size, and a cat born then would start at
        // its left edge, not in the middle.
        if bounds.size.width < LEAST {
            return;
        }
        let now = cx.background_executor().now();
        let t = now.duration_since(*self.began.get_or_insert(now)).as_secs_f64();
        // On whole px, so the rows it is drawn in meet.
        let origin = point(bounds.left().round(), bounds.top().round());
        let pointer = self.pointer.map(|pointer| Pointer { x: pointer.x - f32::from(origin.x), y: pointer.y - f32::from(origin.y), ..pointer });
        let sees = Inputs {
            width: bounds.size.width.into(),
            height: f32::from(bounds.size.height).round(),
            still: cx.reduce_motion(),
            hour: f64::from(chrono::Local::now().num_seconds_from_midnight()) / 3600.,
            pointer,
            reactions: cx.global::<CurrentReactions>().0,
        };
        let alive = self.alive.get_or_insert_with(|| Alive::new(self.pet.clone(), sees, t));
        if let Some(pet) = self.becomes.take() {
            alive.becomes(pet, sees, t);
        }
        alive.see(sees, t);
        self.told.drain(..).for_each(|event| alive.hear(event, t));
        let frame = alive.frame(t);

        let look = &cx.global::<CurrentLook>().0;
        let colours: Vec<_> = frame.colours.iter().map(|mix| hsla(mix.colour(|token| look.color(token)))).collect();
        let quad = |x: f32, y: f32, w: f32, h: f32, ink: usize, alpha: f32| fill(Bounds::new(origin + point(px(x), px(y)), size(px(w), px(h))), colours[ink].opacity(alpha));
        if self.pet.lane().is_some() {
            // Thousands of rectangles, none over another: one layer, so the
            // window does not work out which lies over which.
            let round = f32::from(self.round);
            window.paint_layer(|window| {
                for Draw { x, y, w, h, ink, alpha } in frame.draws {
                    let aside = corner(sees.height - y - h, round);
                    let (left, right) = (x.max(aside), (x + w).min(sees.width - aside));
                    if left < right {
                        window.paint_quad(quad(left, y, right - left, h, ink, alpha));
                    }
                }
            });
        } else {
            for Draw { x, y, w, h, ink, alpha } in frame.draws {
                window.paint_quad(quad(x, y, w, h, ink, alpha));
            }
        }

        self.wake = None;
        match frame.next {
            Some(due) if due > t => {
                let wait = cx.background_executor().timer(Duration::from_secs_f64(due - t));
                self.wake = Some(cx.spawn(async move |pet, cx| {
                    wait.await;
                    // The window may be gone by then; so is the pet.
                    pet.update(cx, |_, cx| cx.notify()).ok();
                }));
            }
            Some(_) => {
                let pet = cx.entity_id();
                window.on_next_frame(move |_, cx| cx.notify(pet));
            }
            None => {}
        }
    }
}

/// How far in a corner of `round` px reaches, `up` px over the bottom.
fn corner(up: f32, round: f32) -> f32 {
    let over = (round - up).max(0.);
    round - (round * round - over * over).max(0.).sqrt()
}

// (GPUI brings its test window only on a computer.)
#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use dry_core::pet::{Pet, Reactions, shipped};
    use gpui::{AppContext as _, TestAppContext};

    use super::*;

    #[test]
    fn a_corner_takes_most_at_the_bottom_and_nothing_above_it() {
        assert_eq!([corner(0., 10.), corner(10., 10.), corner(40., 10.), corner(0., 0.)], [10., 0., 0., 0.]);
        assert_eq!(corner(4., 10.), 2.);
    }

    fn read(name: &str, text: &str) -> Arc<Pet> {
        Arc::new(Pet::read(name, text).unwrap())
    }

    #[gpui::test]
    fn a_pet_listens_while_it_is_picked_has_hooks_and_may_react(cx: &mut TestAppContext) {
        cx.update(|cx| cx.set_global(CurrentReactions(Reactions::All)));
        let cat = read("cat", shipped("cat").unwrap());
        let view = cx.new(|_| PetView::new(cat.clone(), None));
        let heard = |cx: &mut TestAppContext| cx.update(|cx| events::is_heard(cx));
        assert!(!heard(cx));
        view.update(cx, |pet, cx| pet.attach(Reactions::All, cx));
        assert!(heard(cx));
        cx.update(|cx| events::tell_all(&[Event::Thinking, Event::Morning], cx));
        view.update(cx, |pet, _| assert_eq!(pet.told, [Event::Thinking], "only what it has a hook for"));

        // The person turns them off, and on again.
        view.update(cx, |pet, cx| pet.attach(Reactions::None, cx));
        assert!(!heard(cx));
        view.update(cx, |pet, cx| pet.attach(Reactions::Few, cx));
        assert!(heard(cx));

        // Its file is saved with no hooks left, then with them again.
        let bare = read("cat", shipped("cat").unwrap().split("## hooks").next().unwrap());
        for (pet, listens) in [(bare, false), (cat, true)] {
            view.update(cx, |view, cx| {
                view.become_pet(pet);
                view.attach(Reactions::All, cx);
            });
            assert_eq!(heard(cx), listens);
        }
        // Another is picked, or none: this one is let go of.
        drop(view);
        // (What was let go of is gone at the end of the next turn.)
        cx.update(|_| {});
        assert!(!heard(cx));
    }
}
