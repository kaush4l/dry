//! The picked pet, living (`dry_core::pet` has its life). Here it is told
//! what it sees, in the place the view gives it, and painted in its
//! colours, the theme's where its file says so. It takes no click: what
//! lies over it has them first, and it only listens.
//!
//! It asks for a picture only when its own next one is due: the land goes by
//! at its pace, a sitting cat waits for its next blink, and a sleeping one
//! asks for nothing until the pointer moves. A picture is the whole window
//! drawn again, so when the window is drawn for another reason (a letter
//! typed) the pet's last picture is painted as it was, and while it moves
//! the pointer waits for its next one.
//!
//! A pet whose file has hooks listens to what happens in the app
//! (`events.rs`) for as long as it is the picked one, and the person lets
//! pets react; then it is let go of, and nothing is told.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use chrono::Timelike as _;
use dry_core::Event;
use dry_core::pet::{Alive, Draw, Frame, Inputs, Pet, Pointer, Reactions};
use gpui::{
    App, Bounds, Context, DispatchPhase, Global, HitboxBehavior, IntoElement, MouseDownEvent, MouseExitEvent, MouseMoveEvent, Pixels, Point, Render, ScrollHandle, Styled, Task, Window, canvas, fill, point, px, size,
};
use web_time::Instant;

use crate::bridge::{CurrentLook, hsla};
use crate::events::{self, Listening};
use crate::motion;

/// The pet the preferences pick; `None` for none.
pub struct CurrentPet(pub Option<Arc<Pet>>);

impl Global for CurrentPet {}

/// What the person lets it react to.
pub struct CurrentReactions(pub Reactions);

impl Global for CurrentReactions {}

/// Where in the window a pet lives, when that is not its own canvas:
/// written by the page as it is laid out, read as the pet is painted.
#[derive(Clone, Default)]
pub struct Place {
    pub bounds: Rc<Cell<Bounds<Pixels>>>,
    /// The columns it walks behind, each with its place in what it holds.
    pub columns: Rc<RefCell<Vec<ScrollHandle>>>,
}

impl Place {
    /// Whether a column has more to read below, so that words stand where the pet walks. One that is at its
    /// end has left it room under its last row.
    fn is_under_words(&self) -> bool {
        self.columns.borrow().iter().any(|column| column.max_offset().y + column.offset().y > px(1.))
    }
}

/// How much of a pet is seen under words: enough to know it is there, and too little to be in their way.
const UNDER_WORDS: f32 = 0.16;

/// The narrowest place it lives in, in px: the cat keeps 24 from each side.
const LEAST: Pixels = px(48.);

/// A pet on the move draws its next picture within this long, in seconds:
/// where the pointer went can wait for that.
const SOON: f64 = 0.11;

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
    /// The top left of where it lives, in the window.
    origin: Point<Pixels>,
    /// The lower corners of its lane, which are the canvas's own.
    pub round: Pixels,
    /// Its last picture, and what it saw then; `None` once the next is due.
    shown: Option<(Inputs, Frame)>,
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
                let bounds = lives.map_or(bounds, |place| place.bounds.get());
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
        PetView { pet, alive: None, becomes: None, told: Vec::new(), listening: None, place, began: None, pointer: None, origin: Point::default(), round: px(0.), shown: None, wake: None }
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
        if self.pointer == heard {
            return;
        }
        let same = self.pointer.is_some_and(|pointer| (pointer.clicks, pointer.inside) == (clicks, inside));
        self.pointer = heard;
        if !same || !self.is_moving(cx) && self.minds() {
            cx.notify();
        }
    }

    /// Seconds since it was first painted.
    fn clock(&mut self, cx: &App) -> f64 {
        let now = cx.background_executor().now();
        now.duration_since(*self.began.get_or_insert(now)).as_secs_f64()
    }

    /// Its next picture is due. A timer may come a little early (a browser's
    /// counts whole milliseconds), so the last picture is let go of: painted
    /// again, it would wait for a timer that is spent.
    fn woken(&mut self, cx: &mut Context<Self>) {
        self.shown = None;
        cx.notify();
    }

    /// Whether its next picture comes in a moment, asked for or not.
    fn is_moving(&mut self, cx: &App) -> bool {
        let soon = self.clock(cx) + SOON;
        self.shown.as_ref().and_then(|(_, frame)| frame.next).is_some_and(|next| next < soon)
    }

    /// Whether where the pointer is now could change what it does.
    fn minds(&self) -> bool {
        self.alive.as_ref().zip(self.pointer).is_none_or(|(alive, pointer)| alive.minds(from(self.origin, pointer)))
    }

    /// Its picture at `t`, seeing `sees`: the last one, while that is still
    /// what it looks like, or a new one, and then whether it is new.
    fn picture(&mut self, sees: Inputs, t: f64) -> (Frame, bool) {
        if let Some((saw, frame)) = self.shown.take()
            && self.told.is_empty()
            && self.becomes.is_none()
            && frame.next.is_none_or(|next| t < next)
            && (Inputs { hour: saw.hour, ..sees } == saw || sees.only_moved(saw) && frame.next.is_some_and(|next| next < t + SOON))
        {
            self.shown = Some((saw, frame.clone()));
            return (frame, false);
        }
        let alive = self.alive.get_or_insert_with(|| Alive::new(self.pet.clone(), sees, t));
        if let Some(pet) = self.becomes.take() {
            alive.becomes(pet, sees, t);
        }
        alive.see(sees, t);
        self.told.drain(..).for_each(|event| alive.hear(event, t));
        let frame = alive.frame(t);
        self.shown = Some((sees, frame.clone()));
        (frame, true)
    }

    /// Tell the pet what it sees now, paint it in `bounds`, and come back
    /// when its picture next changes.
    fn paint(&mut self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        // A window opens with no size, and a cat born then would start at
        // its left edge, not in the middle.
        if bounds.size.width < LEAST {
            return;
        }
        let t = self.clock(cx);
        // On whole px, so the rows it is drawn in meet.
        let origin = point(bounds.left().round(), bounds.top().round());
        self.origin = origin;
        let pointer = self.pointer.map(|pointer| from(origin, pointer));
        let sees = Inputs {
            width: bounds.size.width.into(),
            height: f32::from(bounds.size.height).round(),
            still: motion::is_reduced(cx),
            saving: motion::saves_power(cx),
            hour: f64::from(chrono::Local::now().num_seconds_from_midnight()) / 3600.,
            pointer,
            reactions: cx.global::<CurrentReactions>().0,
        };
        let (frame, is_new) = self.picture(sees, t);
        let look = &cx.global::<CurrentLook>().0;
        let colours: Vec<_> = frame.colours.iter().map(|mix| hsla(mix.colour(|token| look.color(token)))).collect();
        let seen = if self.place.as_ref().is_some_and(Place::is_under_words) { UNDER_WORDS } else { 1. };
        let quad = |x: f32, y: f32, w: f32, h: f32, ink: usize, alpha: f32| fill(Bounds::new(origin + point(px(x), px(y)), size(px(w), px(h))), colours[ink].opacity(alpha * seen));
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

        // The one waited for is still to come: `wake` has not fired.
        if !is_new {
            return;
        }
        self.wake = None;
        match frame.next {
            Some(due) if due > t => {
                let wait = cx.background_executor().timer(Duration::from_secs_f64(due - t));
                self.wake = Some(cx.spawn(async move |pet, cx| {
                    wait.await;
                    // The window may be gone by then; so is the pet.
                    pet.update(cx, |pet, cx| pet.woken(cx)).ok();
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

/// The pointer as the pet sees it, from the top left of its place.
fn from(origin: Point<Pixels>, pointer: Pointer) -> Pointer {
    Pointer { x: pointer.x - f32::from(origin.x), y: pointer.y - f32::from(origin.y), ..pointer }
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
    use dry_core::{Look, LowPower};
    use gpui::{AppContext as _, Entity, InteractiveElement as _, Modifiers, ParentElement as _, StatefulInteractiveElement as _, TestAppContext, VisualTestContext, div};

    use super::*;

    #[test]
    fn a_corner_takes_most_at_the_bottom_and_nothing_above_it() {
        assert_eq!([corner(0., 10.), corner(10., 10.), corner(40., 10.), corner(0., 0.)], [10., 0., 0., 0.]);
        assert_eq!(corner(4., 10.), 2.);
    }

    fn read(name: &str, text: &str) -> Arc<Pet> {
        Arc::new(Pet::read(name, text).unwrap())
    }

    /// Wide enough for a cat, the pointer at `x`.
    fn sees(x: f32) -> Inputs {
        Inputs { width: 800., height: 600., still: false, saving: false, hour: 12., pointer: Some(Pointer { x, y: 300., clicks: 0, inside: true }), reactions: Reactions::All }
    }

    #[test]
    fn the_window_drawn_for_another_reason_gets_the_last_picture_again() {
        let mut view = PetView::new(read("cat", shipped("cat").unwrap()), None);
        let (first, is_new) = view.picture(sees(100.), 0.);
        assert!(is_new);
        let due = first.next.unwrap();
        let (again, is_new) = view.picture(Inputs { hour: 13., ..sees(100.) }, due / 2.);
        assert_eq!((again.draws, is_new), (first.draws, false));
        assert!(view.picture(sees(100.), due).1, "due");
        // What the person or the app does is never put off.
        let t = due + 0.001;
        assert!(view.picture(Inputs { saving: true, ..sees(100.) }, t).1);
        view.told.push(Event::Waiting);
        assert!(view.picture(Inputs { saving: true, ..sees(100.) }, t).1);
        let click = Some(Pointer { x: 100., y: 300., clicks: 1, inside: true });
        assert!(view.picture(Inputs { saving: true, pointer: click, ..sees(100.) }, t).1);
    }

    /// `name` alive in a window of its own, drawn once.
    fn shown<'a>(name: &str, low_power: LowPower, cx: &'a mut TestAppContext) -> (Entity<PetView>, &'a mut VisualTestContext) {
        cx.update(|cx| {
            cx.set_global(CurrentLook(Look::new(dry_core::Theme::built_in())));
            cx.set_global(CurrentReactions(Reactions::All));
            motion::save_power(low_power, cx);
        });
        let pet = read(name, shipped(name).unwrap());
        cx.add_window_view(|_, _| PetView::new(pet, None))
    }

    fn move_to(x: f32, cx: &mut VisualTestContext) {
        cx.simulate_mouse_move(point(px(x), px(300.)), None, Modifiers::default());
    }

    fn pass(seconds: f64, cx: &mut VisualTestContext) {
        cx.executor().advance_clock(Duration::from_secs_f64(seconds));
        cx.run_until_parked();
    }

    /// When its next picture is due: another time for each new picture.
    fn due(view: &Entity<PetView>, cx: &mut VisualTestContext) -> Option<f64> {
        view.update(cx, |pet, _| pet.shown.as_ref().and_then(|(_, frame)| frame.next))
    }

    /// Where the pointer was in its last picture.
    fn saw(view: &Entity<PetView>, cx: &mut VisualTestContext) -> Option<f32> {
        view.update(cx, |pet, _| pet.shown.as_ref().and_then(|(sees, _)| sees.pointer).map(|pointer| pointer.x))
    }

    /// A column of 100 px with something of 300 in it.
    struct Column(ScrollHandle);

    impl Render for Column {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().id("column").h(px(100.)).w(px(100.)).overflow_y_scroll().track_scroll(&self.0).child(div().h(px(300.)).w_full())
        }
    }

    #[gpui::test]
    fn a_pet_is_faint_while_there_is_more_to_read_where_it_walks(cx: &mut TestAppContext) {
        let place = Place::default();
        assert!(!place.is_under_words(), "no column yet");
        let handle = ScrollHandle::new();
        place.columns.borrow_mut().push(handle.clone());
        let (_, cx) = cx.add_window_view(|_, _| Column(handle.clone()));
        cx.run_until_parked();
        assert!(place.is_under_words());
        handle.scroll_to_bottom();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        assert!(!place.is_under_words(), "at its end the last row stands above the pet's room");
    }

    #[gpui::test]
    fn a_pet_woken_before_its_picture_is_due_goes_on(cx: &mut TestAppContext) {
        let (view, cx) = shown("journey", LowPower::Off, cx);
        for _ in 0..3 {
            let first = due(&view, cx).unwrap();
            // The clock stands still: as early as a timer can come.
            view.update(cx, |pet, cx| {
                pet.wake = None;
                pet.woken(cx);
            });
            cx.run_until_parked();
            pass(0.05, cx);
            assert!(due(&view, cx).unwrap() > first, "it stopped");
        }
    }

    #[gpui::test]
    fn a_pet_on_the_move_takes_the_pointer_in_at_its_next_picture(cx: &mut TestAppContext) {
        let (view, cx) = shown("journey", LowPower::Off, cx);
        move_to(100., cx);
        let asked = Rc::new(Cell::new(0));
        let count = asked.clone();
        let _watch = cx.update(|_, cx| cx.observe(&view, move |_, _| count.set(count.get() + 1)));
        let first = due(&view, cx);
        for x in [110., 120., 130.] {
            move_to(x, cx);
        }
        assert_eq!(asked.get(), 0, "no picture is asked for");
        // The window is drawn all the same: the last picture again, and the
        // timer of the next is kept.
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        assert_eq!((due(&view, cx), saw(&view, cx)), (first, Some(100.)));
        pass(0.05, cx);
        assert!(due(&view, cx) > first);
        assert_eq!(saw(&view, cx), Some(130.));
        // A press is never put off.
        let before = asked.get();
        cx.simulate_mouse_down(point(px(130.), px(300.)), gpui::MouseButton::Left, Modifiers::default());
        assert!(asked.get() > before);
    }

    #[gpui::test]
    fn in_low_power_a_moving_pointer_gets_ten_pictures_a_second_and_none_later_than_that(cx: &mut TestAppContext) {
        let (view, cx) = shown("cat", LowPower::On, cx);
        let (mut pictures, mut last, mut longest, mut waiting) = (0, due(&view, cx), 0f64, 0.);
        for step in 0..600 {
            let x = 400. + (step as f32 / 25.).sin() * 300.;
            move_to(x, cx);
            // As if the page under it changed too, as it does over a button.
            cx.update(|window, _| window.refresh());
            pass(1. / 60., cx);
            waiting += 1. / 60.;
            let now = due(&view, cx);
            if now != last {
                (pictures, last, longest, waiting) = (pictures + 1, now, longest.max(waiting), 0.);
            }
        }
        assert!((80..=101).contains(&pictures), "{pictures} pictures in ten seconds");
        assert!(longest < SOON + 1. / 60., "{longest} s to a picture");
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
