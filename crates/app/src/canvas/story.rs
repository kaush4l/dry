//! story.rs: the kind `story`: a storyboard over what an agent really does. The model writes who is in it
//! (`## cast`) and its scenes; the run (`run.rs`) says which scene it is, what each one shows, and who is
//! awake. The person follows it as it goes on, or goes through it moment by moment, and can say what comes
//! next before they see it: right is what the run did.
//!
//! ```text
//!  ## cast                     ┌───────┐  2. asks for   ┌──────────────┐
//!  - Tool: does it             │ Model │ ─────────────► │ Tool         │   {tool} of this moment
//!    - now: {tool}       ─►    └───────┘                │ now files.op…│
//!  ## It asks for a tool                                └──────────────┘
//!  - when: decides              Moment 3 of 9: It asks for a tool      [◄][►][Follow]
//!  - Model -> Tool: asks for    What comes next?  [A tool works] [It fails] …
//! ```
//!
//! The boxes stay where they are while the run goes on: a live line has one width, and an arrow's words
//! hold no value.

use chat::canvas::Part;
use dry_core::ui::{Icon, icon, word};
use gpui::prelude::FluentBuilder as _;
use gpui::{AnyElement, App, AppContext as _, Entity, IntoElement as _, ParentElement as _, SharedString, Styled as _, Window, div};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::{Disableable as _, Sizable as _, h_flex, v_flex};

use super::graph::{self, Card, Drawing, Line};
use super::run::{Moment, PHASES, Run, VALUES, filled, named, told_in_full};
use crate::chat::ink::Ink;
use crate::components::Typed;
use crate::text::{InStyle as _, sign};

const MOST_IN_THE_CAST: usize = 12;
const MOST_SCENES: usize = 14;
const MOST_ARROWS: usize = 24;
const MOST_LINES: usize = 4;

#[derive(Debug, Clone, PartialEq, Default)]
struct Story {
    cast: Vec<Object>,
    scenes: Vec<Scene>,
}

#[derive(Debug, Clone, PartialEq, Default)]
struct Object {
    name: String,
    about: String,
    /// What it shows of the moment: `now`, `{tool}`.
    lines: Vec<(String, String)>,
    /// The drawing on this canvas that it looks like.
    looks: Option<String>,
    wakes: Vec<When>,
}

#[derive(Debug, Clone, PartialEq, Default)]
struct Scene {
    name: String,
    when: Vec<When>,
    moves: Vec<(String, String, String)>,
    says: Option<String>,
    learn: Option<String>,
}

/// One of the ways it may be: all of these hold.
type When = Vec<Holds>;

#[derive(Debug, Clone, PartialEq)]
enum Holds {
    Phase(String),
    /// The value is this, or a tool is of this artifact.
    Is(String, String),
    MoreThan(String, f64),
}

impl Holds {
    fn read(words: &str) -> Result<Holds, String> {
        let words = words.trim();
        let value = |name: &str| {
            let name = name.trim().trim_matches(['{', '}']).to_string();
            if VALUES.contains(&name.as_str()) { Ok(name) } else { Err(not_a_value(&name)) }
        };
        if let Some((name, is)) = words.split_once('=') {
            return Ok(Holds::Is(value(name)?, is.trim().to_string()));
        }
        if let Some((name, number)) = words.split_once('>') {
            return Ok(Holds::MoreThan(value(name)?, number.trim().parse().map_err(|_| format!("`{words}`: {} is not a number", number.trim()))?));
        }
        if PHASES.contains(&words) { Ok(Holds::Phase(words.to_string())) } else { Err(format!("`{words}` is nothing that can be happening (there are: {}); or write a value, `tool = files` or `calls > 3`", PHASES.join(", "))) }
    }

    fn at(&self, moment: &Moment) -> bool {
        let value = |name: &str| moment.get(name).map(String::as_str).unwrap_or_default();
        match self {
            Holds::Phase(phase) => value("phase") == phase,
            Holds::Is(name, is) => value(name) == is || value(name).strip_prefix(is.as_str()).is_some_and(|rest| name == "tool" && rest.starts_with('.')),
            Holds::MoreThan(name, number) => value(name).parse::<f64>().is_ok_and(|value| value > *number),
        }
    }
}

fn not_a_value(name: &str) -> String {
    format!("{name}: no such value of a run (there are: {})", VALUES.join(", "))
}

/// `acts and tool = files, fails`: one of two ways.
fn when(words: &str) -> Result<Vec<When>, String> {
    words.split(',').map(|way| way.split(" and ").map(Holds::read).collect()).collect()
}

fn holds(ways: &[When], moment: &Moment) -> bool {
    ways.iter().any(|way| way.iter().all(|one| one.at(moment)))
}

// ── Reading it ───────────────────────────────────────────────────────────

pub fn check(text: &str) -> Result<(), String> {
    read(text).map(|_| ())
}

fn read(text: &str) -> Result<Story, String> {
    let mut story = Story::default();
    let mut is_in_the_cast = false;
    for (number, line) in text.lines().enumerate().filter(|(_, line)| !line.trim().is_empty()) {
        let told = |why: String| format!("line {}: {why}", number + 1);
        if let Some(name) = line.strip_prefix("## ").map(str::trim) {
            is_in_the_cast = name == "cast";
            if !is_in_the_cast {
                story.scenes.push(Scene { name: name.to_string(), ..Scene::default() });
            }
            continue;
        }
        let is_inside = line.starts_with(char::is_whitespace);
        let line = line.trim().trim_start_matches("- ");
        let (key, words) = line.split_once(':').map_or((line.trim(), ""), |(key, words)| (key.trim(), words.trim()));
        // (Only between two names: in the words that are read an arrow is one.)
        let key = &key.replace('→', "->");
        named(words).into_iter().find(|name| !VALUES.contains(name)).map_or(Ok(()), |name| Err(told(not_a_value(name))))?;
        if is_in_the_cast {
            story.take_in(is_inside, key, words).map_err(told)?;
        } else {
            let scene = story.scenes.last_mut().ok_or_else(|| told("begin with `## cast` and who is in it, then a scene, `## It asks for a tool`".to_string()))?;
            scene.take_in(key, words).map_err(told)?;
        }
    }
    story.fits()?;
    Ok(story)
}

impl Story {
    fn take_in(&mut self, is_inside: bool, key: &str, words: &str) -> Result<(), String> {
        match (is_inside, self.cast.last_mut()) {
            (false, _) => self.cast.push(Object { name: key.to_string(), about: words.to_string(), ..Object::default() }),
            (true, None) => return Err(format!("`{key}` is of nobody: first a name, `- Tool: does it`")),
            (true, Some(object)) => match key {
                "looks" => object.looks = Some(words.to_string()),
                "wakes" => object.wakes = when(words)?,
                _ => object.lines.push((key.to_string(), words.to_string())),
            },
        }
        Ok(())
    }

    /// Whether it can be drawn and followed.
    fn fits(&self) -> Result<(), String> {
        if self.cast.is_empty() || self.scenes.is_empty() {
            return Err("a story has a `## cast`, `- Tool: does it`, and scenes, `## It asks for a tool` with `- when: decides`".to_string());
        }
        let arrows: usize = self.scenes.iter().map(|scene| scene.moves.len()).sum();
        for (there, most, what) in [(self.cast.len(), MOST_IN_THE_CAST, "in the cast"), (self.scenes.len(), MOST_SCENES, "scenes"), (arrows, MOST_ARROWS, "arrows")] {
            if there > most {
                return Err(format!("{there} {what} are too many to follow: at most {most}"));
            }
        }
        for object in &self.cast {
            if self.cast.iter().filter(|other| other.name == object.name).count() > 1 {
                return Err(format!("{}: twice in the cast", object.name));
            }
            if object.lines.len() > MOST_LINES {
                return Err(format!("{}: {} lines; {MOST_LINES} at most", object.name, object.lines.len()));
            }
        }
        for scene in &self.scenes {
            if scene.when.is_empty() {
                return Err(format!("the scene {}: say when it is, `- when: decides`", scene.name));
            }
            if self.scenes.iter().filter(|other| other.name == scene.name).count() > 1 {
                return Err(format!("two scenes are called {}", scene.name));
            }
            for (from, to, _) in &scene.moves {
                if let Some(gone) = [from, to].into_iter().find(|name| self.place(name).is_none()) {
                    return Err(format!("the scene {}: {gone} is not in the cast (there are: {})", scene.name, self.cast.iter().map(|object| object.name.as_str()).collect::<Vec<_>>().join(", ")));
                }
                if from == to {
                    return Err(format!("the scene {}: {from} -> {to} leads nowhere. For something it does by itself, give it `- wakes:`", scene.name));
                }
            }
        }
        Ok(())
    }

    fn place(&self, name: &str) -> Option<usize> {
        self.cast.iter().position(|object| object.name == name)
    }

    /// The first scene that this moment is.
    fn scene(&self, moment: &Moment) -> Option<usize> {
        self.scenes.iter().position(|scene| holds(&scene.when, moment))
    }

    /// The next moment that has a scene, and which.
    fn next(&self, moments: &[Moment], at: usize) -> Option<(usize, usize)> {
        moments.iter().enumerate().skip(at + 1).find_map(|(place, moment)| Some((place, self.scene(moment)?)))
    }
}

impl Scene {
    fn take_in(&mut self, key: &str, words: &str) -> Result<(), String> {
        match key {
            "when" => self.when = when(words)?,
            "says" => self.says = Some(words.to_string()),
            "learn" => self.learn = Some(words.to_string()),
            _ => {
                let (from, to) = key.split_once("->").ok_or_else(|| format!("`{key}`: a scene has `when`, `says`, `learn`, and moves, `Model -> Tool: asks for`"))?;
                if !named(words).is_empty() {
                    return Err(format!("`{key}: {words}`: an arrow's words stay the same, so that nothing moves. Put the value in `- says:`, or in a line of the cast"));
                }
                self.moves.push((from.trim().to_string(), to.trim().to_string(), words.to_string()));
            }
        }
        Ok(())
    }
}

// ── Where the person is ──────────────────────────────────────────────────

/// `12/3`: the moment at 3 of the request that began at 12. Empty, or of another request: they follow it.
fn walked_to(walked: &str, run: &Run) -> Option<usize> {
    let (began, at) = walked.split_once('/')?;
    let at = at.parse::<usize>().ok().filter(|at| *at < run.moments.len())?;
    (began.parse::<usize>().ok()? == run.began).then_some(at)
}

pub fn at(_: &str, walked: &str, run: &Run) -> Option<String> {
    walked_to(walked, run).map(|at| format!("moment {} of the run", at + 1))
}

/// What the person said would come next, in one request.
#[derive(Debug, Default)]
struct Guesses {
    right: usize,
    all: usize,
    /// How the last one went, and the moment it led to.
    last: Option<(bool, usize)>,
}

// ── Drawing it ───────────────────────────────────────────────────────────

pub fn draw(id: &str, part: &Part, run: &Run, kept: &mut Typed, ink: &Ink, window: &mut Window, cx: &mut App) -> AnyElement {
    let story = read(&part.text).unwrap_or_default();
    let walked = super::walked(id, part, kept, cx);
    let gone_to = walked_to(walked.read(cx), run);
    let at = gone_to.unwrap_or(run.moments.len().saturating_sub(1));
    let nothing = Moment::new();
    let moment = run.moments.get(at).unwrap_or(&nothing);
    let scene = story.scene(moment);
    let not_known = ink.say.say(word::CANVAS_NOT_KEPT);

    let cards = story.cast.iter().map(|object| {
        let looks = object.looks.as_ref().map(|name| run.drawings.get(name).ok_or_else(|| name.clone()).cloned());
        // (Its drawing may come after it, or be taken off.)
        let missing = looks.as_ref().and_then(|looks| looks.as_ref().err()).map(|name| (ink.say.fill(word::CANVAS_NO_DRAWING, &[("name", name)]), String::new()));
        let about = Some((object.about.clone(), String::new())).filter(|(about, _)| !about.is_empty());
        let lines = object.lines.iter().map(|(name, words)| (name.clone(), filled(words, moment, not_known)));
        Card { title: object.name.clone(), lines: about.into_iter().chain(missing).chain(lines).collect(), picture: looks.and_then(Result::ok), is_live: true, is_awake: holds(&object.wakes, moment) }
    });
    let lines = story.scenes.iter().enumerate().flat_map(|(number, scene)| scene.moves.iter().map(move |(from, to, words)| (number, from, to, words)));
    let lines = lines.filter_map(|(number, from, to, words)| Some(Line { from: story.place(from)?, to: story.place(to)?, words: words.clone(), number: Some(number + 1) }));
    let drawing = Drawing { cards: cards.collect(), lines: lines.collect(), marked: scene.map(|scene| scene + 1) };
    let drawn = graph::draw(id, &drawing, kept, ink, window, cx);

    let whole = v_flex().w_full().min_w_0().gap(ink.gap[1]).child(drawn);
    if run.moments.is_empty() {
        return whole.child(ink.hint(word::CANVAS_NO_RUN)).into_any_element();
    }
    let go = {
        let (walked, began) = (walked.clone(), run.began);
        move |to: Option<usize>, window: &mut Window, cx: &mut App| {
            walked.update(cx, |walked, _| *walked = to.map(|to| format!("{began}/{to}")).unwrap_or_default());
            window.refresh();
        }
    };
    let step = |name: &'static str, icon: Icon, to: Option<usize>, says| {
        let go = go.clone();
        Button::new(SharedString::from(format!("{id}, {name}"))).icon(sign(icon)).accessibility_label(ink.say.say(says)).small().ghost().disabled(to.is_none()).on_click(move |_, window, cx| go(to, window, cx))
    };
    let follow = {
        let go = go.clone();
        Button::new(SharedString::from(format!("{id}, follow"))).label(ink.say.say(word::CANVAS_FOLLOW)).small().ghost().disabled(gone_to.is_none()).on_click(move |_, window, cx| go(None, window, cx))
    };
    let what = scene.map_or(ink.say.say(word::CANVAS_NO_SCENE), |scene| story.scenes[scene].name.as_str());
    let told = ink.say.fill(word::CANVAS_MOMENT, &[("at", &(at + 1).to_string()), ("all", &run.moments.len().to_string()), ("what", what)]);
    let walk = h_flex().w_full().gap(ink.gap[0]).child(step("back", icon::STEP_BACK, at.checked_sub(1), word::CANVAS_BACK)).child(step("on", icon::STEP_ON, Some(at + 1).filter(|to| *to < run.moments.len()), word::CANVAS_ON)).child(div().flex_1().min_w_0().in_style(&ink.small).child(told)).child(follow);
    let of_the_scene = scene.map(|scene| &story.scenes[scene]).map(|scene| {
        let told = |words: &Option<String>| words.as_ref().and_then(|words| told_in_full(words, moment));
        let says = told(&scene.says).map(|says| div().in_style(&ink.small).child(says));
        v_flex().w_full().min_w_0().gap(ink.gap[0]).children(says).children(told(&scene.learn).map(|learn| ink.note(learn)))
    });
    let guesses: Entity<Guesses> = kept.get_or_make_from(&format!("{id}, guesses"), &format!("{}\n{}", run.began, part.text), || cx.new(|_| Guesses::default()));
    whole.child(walk).children(of_the_scene).children(guess(id, &story, run, at, gone_to.is_some(), guesses, go, ink, cx)).into_any_element()
}

/// What comes next, asked before it is shown: only of one who goes through it, since what goes on has no next yet.
#[expect(clippy::too_many_arguments, reason = "all of it is the one place this is drawn from")]
fn guess(id: &str, story: &Story, run: &Run, at: usize, is_walking: bool, guesses: Entity<Guesses>, go: impl Fn(Option<usize>, &mut Window, &mut App) + Clone + 'static, ink: &Ink, cx: &App) -> Option<AnyElement> {
    let so_far = guesses.read(cx);
    let how = so_far.last.filter(|(_, led_to)| *led_to == at && is_walking).map(|(is_right, _)| {
        let (says, colour) = if is_right { (word::CANVAS_RIGHT, ink.done) } else { (word::CANVAS_WRONG, ink.attention) };
        let came = story.scene(&run.moments[at]).map_or("", |scene| story.scenes[scene].name.as_str());
        div().in_style(&ink.small).text_color(colour).child(ink.say.fill(says, &[("what", came), ("right", &so_far.right.to_string()), ("all", &so_far.all.to_string())]))
    });
    let next = story.next(&run.moments, at).filter(|_| is_walking);
    let asks = next.map(|(to, comes)| {
        let one = |(number, scene): (usize, &Scene)| {
            let (guesses, go) = (guesses.clone(), go.clone());
            Button::new(SharedString::from(format!("{id}, next is {}", scene.name))).label(scene.name.clone()).small().outline().on_click(move |_, window, cx| {
                guesses.update(cx, |guesses, _| guesses.say(number == comes, to));
                go(Some(to), window, cx);
            })
        };
        v_flex().w_full().gap(ink.gap[0]).child(ink.heading(ink.say.say(word::CANVAS_NEXT))).child(h_flex().w_full().flex_wrap().gap(ink.gap[0]).children(story.scenes.iter().enumerate().map(one)))
    });
    let is_there = how.is_some() || asks.is_some();
    is_there.then(|| v_flex().w_full().min_w_0().gap(ink.gap[1]).when_some(how, |this, how| this.child(how)).children(asks).into_any_element())
}

impl Guesses {
    fn say(&mut self, is_right: bool, led_to: usize) {
        self.all += 1;
        self.right += usize::from(is_right);
        self.last = Some((is_right, led_to));
    }
}

#[cfg(test)]
mod tests {
    use super::super::run::tests::a_run;
    use super::*;
    #[cfg(target_family = "wasm")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    const LOOP: &str = "## cast\n- Model: thinks\n  - answers: {answers}\n  - wakes: thinks\n- Tool: does it\n  - now: {tool}\n  - looks: hand\n\n## It asks for a tool\n- when: decides\n- Model -> Tool: asks for\n- says: It wants {tool}.\n\n## A file is opened\n- when: acts and tool = files\n- Tool → Model: gives\n- learn: The model sees only what comes back.\n\n## It goes wrong\n- when: fails, stopped\n\n## It answers\n- when: replies";

    #[test]
    fn a_run_says_which_scene_it_is_and_who_is_awake() {
        let (story, run) = (read(LOOP).unwrap(), a_run(false));
        let scenes: Vec<Option<usize>> = run.moments.iter().map(|moment| story.scene(moment)).collect();
        assert_eq!(scenes, [None, None, Some(0), Some(2), None, Some(0), Some(1), None, Some(3)]);
        let awake: Vec<bool> = run.moments.iter().map(|moment| holds(&story.cast[0].wakes, moment)).collect();
        assert_eq!(awake, [false, true, false, false, true, false, false, true, false]);
        assert_eq!(story.cast[1].looks.as_deref(), Some("hand"));
        let says = read(&LOOP.replacen("It wants {tool}.", "prompt → answer", 1)).unwrap();
        assert_eq!(says.scenes[0].says.as_deref(), Some("prompt → answer"));
    }

    #[test]
    fn what_comes_next_is_what_the_run_did() {
        let (story, run) = (read(LOOP).unwrap(), a_run(false));
        // After the call that failed the model thinks, which is no scene here: the next is its new call.
        assert_eq!((story.next(&run.moments, 2), story.next(&run.moments, 3), story.next(&run.moments, 8)), (Some((3, 2)), Some((5, 0)), None));
        let mut guesses = Guesses::default();
        guesses.say(true, 3);
        guesses.say(false, 5);
        assert_eq!((guesses.right, guesses.all, guesses.last), (1, 2, Some((false, 5))));
    }

    #[test]
    fn who_went_back_stays_there_until_another_request_begins() {
        let run = a_run(false);
        assert_eq!((walked_to("1/3", &run), walked_to("0/3", &run), walked_to("1/99", &run), walked_to("", &run)), (Some(3), None, None, None));
        assert_eq!((at(LOOP, "1/3", &run).unwrap().as_str(), at(LOOP, "", &run), at(LOOP, "0/3", &run)), ("moment 4 of the run", None, None));
    }

    #[test]
    fn a_condition_is_a_phase_a_value_or_a_number() {
        let run = a_run(false);
        let is = |words: &str, at: usize| holds(&when(words).unwrap(), &run.moments[at]);
        assert!(is("tool = files.open", 6) && is("tool = files", 6) && !is("tool = file", 6));
        assert!(is("calls > 1", 6) && !is("calls > 2", 6) && !is("tokens > 1", 6), "a number that is not known is not more than another");
    }

    #[test]
    fn a_mistake_says_its_line_and_what_there_is() {
        let wrong = |from: &str, to: &str| check(&LOOP.replacen(from, to, 1)).unwrap_err();
        assert!(wrong("when: decides", "when: chooses").starts_with("line 10: `chooses` is nothing that can be happening (there are: asked, thinks, "));
        assert!(wrong("{answers}", "{price}").starts_with("line 3: price: no such value of a run (there are: phase, "));
        assert!(wrong("asks for\n", "asks for {tool}\n").contains("an arrow's words stay the same"));
        assert_eq!(wrong("Model -> Tool", "Model -> Hand"), "the scene It asks for a tool: Hand is not in the cast (there are: Model, Tool)");
        assert!(wrong("- when: replies", "").contains("say when it is"));
        assert!(check("- Tool: does it").unwrap_err().contains("begin with `## cast`") && check("").is_err());
    }
}
