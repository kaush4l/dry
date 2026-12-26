//! canvas.rs: the artifact `canvas`: a design the person can see, walk through and speak about
//! before any code is written. It holds parts of different kinds (a mockup to press, a flow, the
//! objects); what a kind is, only the app that draws it knows (`Kinds`).
//!
//! ```text
//! canvas.show(screens, mockup, text) ─► the file read again ─► changed ─► written: DESIGN.canvas.md, in the agent's folder
//! before each prompt                 ─► the file read again ─► Canvases ─► # Open, and the page
//! ```
//!
//! The file is what the canvas is: a later chat, or the person in an editor, changes the same one.
//! So each change is made to what it holds at that moment, and a file that cannot be read whole is
//! never written over. While no machine runs, the canvas is as it was last known.

use std::any::Any;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use engine::inference::{Asked, Makes};
use engine::tool::{Artifact, Call, Called, Live, Made, Part as ToolPart, Tool};
use engine::{EngineSpec, Message, ReactEngine, Said};

use crate::desk::{Desk, Work, parts, unquoted};
use crate::folder::{Home, Look};

pub const CANVAS: &str = "canvas";
/// Beside DESIGN.md, in the agent's folder.
pub const FILE: &str = "DESIGN.canvas.md";
/// The most letters of one part: a drawing with more is no sketch, and all of it is in every prompt.
const MOST: usize = 24_000;
/// The most letters of the whole file: the machine gives no more of one, and what is cut off when it
/// is read would be lost when it is written.
const MOST_OF_THE_FILE: usize = 40_000;
/// The most bytes of a picture that is a file, and how many are asked for at a time: what a
/// command gives back is cut at 16 KB.
const MOST_PICTURE: usize = 400_000;
const AT_A_TIME: usize = 11_400;

/// What the app knows of the kinds a part may be.
pub trait Kinds: Send + Sync {
    fn kinds(&self) -> Vec<Kind>;
    /// Whether it can be drawn, or what is wrong with it.
    fn check(&self, kind: &str, text: &str) -> Result<(), String>;
    /// The step as the kind has it (`3`, a screen's name), or which there are.
    fn step(&self, kind: &str, text: &str, step: &str) -> Result<String, String>;
}

#[derive(Debug, Clone, PartialEq)]
pub struct Kind {
    pub name: &'static str,
    /// What the model writes for one, in a line.
    pub writes: &'static str,
    /// Only a model that makes pictures is told of it.
    pub is_made_as_a_picture: bool,
}

/// Where nothing draws a design: any text of any kind is kept as it is.
struct AsWritten;

impl Kinds for AsWritten {
    fn kinds(&self) -> Vec<Kind> {
        Vec::new()
    }
    fn check(&self, _: &str, _: &str) -> Result<(), String> {
        Ok(())
    }
    fn step(&self, _: &str, _: &str, step: &str) -> Result<String, String> {
        Ok(step.to_string())
    }
}

/// One part, as the model wrote it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Part {
    pub name: String,
    pub kind: String,
    pub text: String,
    /// What of it is happening: a flow's step, or the screen a mockup opens at.
    pub step: Option<String>,
    /// The picture a file in the folder holds, as an address that holds all of it.
    pub carries: Option<String>,
}

/// Every canvas the app knows, by the folder it is in.
pub struct Canvases {
    kinds: Arc<dyn Kinds>,
    known: Mutex<BTreeMap<String, Vec<Part>>>,
}

impl Canvases {
    pub fn new(kinds: Arc<dyn Kinds>) -> Arc<Canvases> {
        Arc::new(Canvases { kinds, known: Mutex::default() })
    }

    pub(crate) fn as_written() -> Arc<Canvases> {
        Canvases::new(Arc::new(AsWritten))
    }

    /// The artifact, made for each agent.
    pub fn made(self: &Arc<Canvases>, desk: &Desk) -> Made {
        let (canvases, desk) = (self.clone(), desk.clone());
        Made { name: CANVAS.into(), make: Arc::new(move |spec| Canvas::of(&canvases, &desk, spec).artifact().into()) }
    }
}

/// The parts on an engine's canvas, in the order shown; none without the artifact.
pub fn shown(engine: &ReactEngine) -> Vec<Part> {
    engine.tools.parts.iter().find_map(canvas_in).map(|canvas| canvas.parts()).unwrap_or_default()
}

/// Tells the model of the kinds it can make, and of no other.
pub(crate) fn tell(engine: &mut ReactEngine, makes: Makes) {
    for part in &mut engine.tools.parts {
        let Some(description) = canvas_in(part).map(|canvas| canvas.description(makes)) else { continue };
        if let ToolPart::Artifact(artifact) = part {
            artifact.description = description;
        }
    }
}

fn canvas_in(part: &ToolPart) -> Option<&Canvas> {
    match part {
        // From "anything that says something of itself" back to the one kind made here.
        ToolPart::Artifact(artifact) if artifact.name == CANVAS => (artifact.context.as_deref()? as &dyn Any).downcast_ref::<Canvas>(),
        _ => None,
    }
}

/// What the machine says of the file.
enum OnFile {
    Holds(Vec<Part>),
    IsNotThere,
    /// It is there, and may not be written over: a sentence on why it was not read whole.
    NotWhole(String),
    /// The machine does not run: what was written since it did, when that is this file.
    Asleep(Option<Vec<Part>>),
    /// Nothing could be asked.
    Unknown(String),
}

/// The canvas after a tool's work.
struct Change {
    parts: Vec<Part>,
    said: String,
    /// The part just shown, by its place.
    shown: Option<usize>,
}

/// One agent's canvas, as its engine works with it.
#[derive(Clone)]
struct Canvas {
    canvases: Arc<Canvases>,
    home: Home,
    /// Its agent's file names the folder: what is on its canvas is looked for before any call.
    is_named: bool,
}

/// Where the agent of this canvas works, when this is one.
pub(crate) fn home(context: &dyn Any) -> Option<Home> {
    context.downcast_ref::<Canvas>().map(|canvas| canvas.home.clone())
}

impl Canvas {
    fn of(canvases: &Arc<Canvases>, desk: &Desk, spec: &EngineSpec) -> Canvas {
        Canvas { canvases: canvases.clone(), home: Home::of(desk, spec), is_named: spec.folder.is_some() }
    }

    fn parts(&self) -> Vec<Part> {
        // What is known of a folder of its name is of another's work.
        if self.home.is_new() {
            return Vec::new();
        }
        self.canvases.known.lock().unwrap().get(&self.home.folder()).cloned().unwrap_or_default()
    }

    fn know(&self, parts: Vec<Part>) {
        self.canvases.known.lock().unwrap().insert(self.home.folder(), parts);
    }

    fn description(&self, makes: Makes) -> String {
        let kinds = self.canvases.kinds.kinds().into_iter().filter(|kind| makes.pictures || !kind.is_made_as_a_picture);
        let kinds: String = kinds.map(|kind| format!("\n- {}: {}", kind.name, kind.writes)).collect();
        format!("A design the person sees beside the chat: they walk through it and say what should be otherwise, before there is code. It is kept in {FILE}. Its parts are of these kinds:{kinds}")
    }

    fn artifact(&self) -> Artifact {
        let kinds = format!("kind: {}", self.canvases.kinds.kinds().iter().map(|kind| kind.name.as_ref()).collect::<Vec<&str>>().join(" | "));
        let parts = vec![
            self.tool("show", &["part", &kinds, "text"], "Puts a part on the canvas under a short name, or gives the part of that name another text in the same place: canvas.show(screens, mockup, the text as a block).", Canvas::shows),
            self.tool("step", &["part", "step"], "Marks what happens now: a flow's step by its number, canvas.step(life, 3), or the screen a mockup opens at, canvas.step(screens, add).", Canvas::steps),
            self.tool("remove", &["part"], "Takes a part off the canvas.", Canvas::removes),
        ];
        Artifact { name: CANVAS.into(), description: self.description(Makes::default()), parts, context: Some(Arc::new(self.clone())) }
    }

    fn tool(&self, name: &str, args: &[&str], description: &str, change: fn(&Canvas, &str) -> Result<Change, String>) -> ToolPart {
        let canvas = self.clone();
        let call: Call = Arc::new(move |input| {
            let (canvas, input) = (canvas.clone(), input.to_string());
            Box::pin(async move {
                // The person, or the agent's own `files.write`, may have changed it since the prompt.
                let unread = match canvas.on_file(true).await {
                    OnFile::Holds(parts) | OnFile::Asleep(Some(parts)) => {
                        canvas.know(parts);
                        None
                    }
                    OnFile::IsNotThere => None,
                    OnFile::NotWhole(problem) => return Err(format!("nothing is changed: {problem}")),
                    OnFile::Asleep(None) => Some("the machine does not run".to_string()),
                    OnFile::Unknown(problem) => Some(problem),
                };
                let Change { mut parts, said, shown } = change(&canvas, &input)?;
                let letters = written(&parts).chars().count();
                if letters > MOST_OF_THE_FILE {
                    return Err(format!("nothing is changed: the canvas would have {letters} letters, and {MOST_OF_THE_FILE} is the most. Make this part shorter, or remove one first"));
                }
                // Only this one's picture: another whose file is gone stops nothing.
                if let Some(at) = shown {
                    canvas.fetch_picture(&mut parts[at]).await?;
                }
                canvas.know(parts.clone());
                // What was not read is not written over.
                let kept = match unread {
                    None => canvas.write(&parts).await.map(|_| ()),
                    Some(problem) => Err(problem),
                };
                Ok(Said::from(match kept {
                    Ok(()) => format!("{said}; kept in {FILE}"),
                    Err(problem) => format!("{said}. It is not kept in {FILE}: {problem}"),
                }))
            })
        });
        ToolPart::Tool(Tool::new(name, description, args, call))
    }

    fn shows(&self, input: &str) -> Result<Change, String> {
        let [name, kind, text] = parts(input, "show(screens, mockup, the text as a block)")?;
        let (name, kind, text) = (name.text.trim().to_string(), kind.text.trim().to_lowercase(), text.lines());
        if name.is_empty() || name.contains(['\n', ':', ',']) {
            return Err("give the part a short name of plain words: show(screens, mockup, …)".to_string());
        }
        if text.len() > MOST {
            return Err(format!("{name}: {} letters; a part has {MOST} at most", text.len()));
        }
        if text.lines().any(|line| line.starts_with("# ")) {
            return Err(format!("{name}: a line that begins with `# ` starts another part in {FILE}. A screen's name has two: ## add"));
        }
        self.canvases.kinds.check(&kind, &text)?;
        let mut parts = self.parts();
        let part = Part { name: name.clone(), kind, text, ..Part::default() };
        let place = parts.iter().position(|there| there.name == name);
        let (at, said) = match place {
            Some(at) => {
                parts[at] = part;
                (at, format!("{name} is changed on the canvas"))
            }
            None => {
                parts.push(part);
                (parts.len() - 1, format!("{name} is on the canvas"))
            }
        };
        Ok(Change { parts, said, shown: Some(at) })
    }

    fn steps(&self, input: &str) -> Result<Change, String> {
        let [name, step] = parts(input, "step(life, 3)")?;
        let mut parts = self.parts();
        let at = place(&parts, &name.text)?;
        let step = self.canvases.kinds.step(&parts[at].kind, &parts[at].text, step.text.trim())?;
        parts[at].step = Some(step.clone());
        let said = format!("{} is at {step}", parts[at].name);
        Ok(Change { parts, said, shown: None })
    }

    fn removes(&self, input: &str) -> Result<Change, String> {
        let mut parts = self.parts();
        let gone = parts.remove(place(&parts, unquoted(input))?);
        Ok(Change { parts, said: format!("{} is off the canvas", gone.name), shown: None })
    }

    /// What the file holds now, each picture as it was already read. A machine is started for it only
    /// where it is asked for.
    async fn on_file(&self, is_asked: bool) -> OnFile {
        if let Err(problem) = self.home.settle().await {
            return OnFile::Unknown(problem);
        }
        let asked = self.home.ask(Work::Look { folder: self.home.folder(), expanded: Vec::new(), open: vec![FILE.into()], needs: is_asked.then(|| FILE.to_string()) }).await;
        let read_look = |said: Said| serde_json::from_str::<Look>(&said.words).map_err(|problem| format!("what the machine said of {FILE} could not be read: {problem}"));
        let look = match asked.and_then(read_look) {
            Ok(look) => look,
            Err(problem) => return OnFile::Unknown(problem),
        };
        let Some(file) = look.files.into_iter().find(|file| file.path == FILE) else {
            return if look.asleep { OnFile::Asleep(None) } else { OnFile::IsNotThere };
        };
        match file.problem {
            // As `unkernel/tools.js` says it.
            Some(problem) if problem.contains("not there") => return OnFile::IsNotThere,
            Some(problem) => return OnFile::NotWhole(format!("{FILE} cannot be read: {problem}")),
            None if file.cut => return OnFile::NotWhole(format!("{FILE} has more than {MOST_OF_THE_FILE} letters, so not all of it is read here, and the rest would be lost. Make the file shorter first")),
            None => {}
        }
        let (mut now, before) = (read(&file.text), self.parts());
        for part in &mut now {
            part.carries = before.iter().find(|old| old.name == part.name && old.text == part.text).and_then(|old| old.carries.clone());
        }
        if look.asleep { OnFile::Asleep(Some(now)) } else { OnFile::Holds(now) }
    }

    fn write(&self, parts: &[Part]) -> Asked<'static, Result<Said, String>> {
        self.home.ask(Work::Write { folder: self.home.folder(), path: FILE.into(), text: written(parts) })
    }

    /// A picture that is a file in the folder, when it is not read yet.
    async fn fetch_picture(&self, part: &mut Part) -> Result<(), String> {
        if part.carries.is_none() && is_a_file(part) {
            part.carries = Some(self.picture(part.text.trim()).await?);
        }
        Ok(())
    }

    /// Read a piece at a time.
    async fn picture(&self, path: &str) -> Result<String, String> {
        let name = path.to_lowercase();
        let form = if name.ends_with(".png") { "png" } else { "jpeg" };
        if path.contains(['\'', '\n']) || path.contains("..") {
            return Err(format!("{path}: not the path of a picture in your folder"));
        }
        let mut whole = String::new();
        for at in (0..=MOST_PICTURE).step_by(AT_A_TIME) {
            let said = self.home.ask(Work::Piece { folder: self.home.folder(), path: path.to_string(), at, most: AT_A_TIME }).await?;
            let piece = said.words.split_whitespace().max_by_key(|word| word.len()).unwrap_or_default();
            let is_base64 = piece.len() > 8 && piece.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"+/=".contains(&byte));
            if is_base64 {
                whole.push_str(piece);
            }
            if !is_base64 || piece.len() < AT_A_TIME / 3 * 4 {
                return if whole.is_empty() { Err(format!("{path}: no picture could be read there: {}", said.words)) } else { Ok(format!("data:image/{form};base64,{whole}")) };
            }
        }
        Err(format!("{path}: over {} KB; make it smaller first", MOST_PICTURE / 1000))
    }
}

/// Whether the part is a picture by the path of a file, not by an address.
fn is_a_file(part: &Part) -> bool {
    let text = part.text.trim();
    let name = text.to_lowercase();
    part.kind == "picture" && !text.contains(':') && [".png", ".jpg", ".jpeg"].iter().any(|end| name.ends_with(end))
}

fn place(parts: &[Part], name: &str) -> Result<usize, String> {
    let name = name.trim();
    let names = || if parts.is_empty() { "none".to_string() } else { parts.iter().map(|part| part.name.as_str()).collect::<Vec<_>>().join(", ") };
    parts.iter().position(|part| part.name == name).ok_or_else(|| format!("{name}: no part by that name (there are: {})", names()))
}

/// The canvas as its file has it: a title for each part, then the text as the model wrote it.
fn written(parts: &[Part]) -> String {
    let mut text = String::from("What DESIGN.md says, to look at. The app draws it; `canvas.show` changes it.\n");
    for part in parts {
        let step = part.step.as_ref().map(|step| format!(", at {step}")).unwrap_or_default();
        text += &format!("\n# {}: {}{step}\n{}\n", part.name, part.kind, part.text.trim_end());
    }
    text
}

fn read(text: &str) -> Vec<Part> {
    let mut parts: Vec<Part> = Vec::new();
    for line in text.lines() {
        if let Some((name, kind)) = line.strip_prefix("# ").and_then(|title| title.split_once(':')) {
            let (kind, step) = kind.split_once(", at ").map_or((kind, None), |(kind, step)| (kind, Some(step.trim().to_string())));
            parts.push(Part { name: name.trim().into(), kind: kind.trim().into(), step, ..Part::default() });
        } else if let Some(part) = parts.last_mut() {
            part.text += &format!("{line}\n");
        }
    }
    parts.iter_mut().for_each(|part| part.text = part.text.trim_matches('\n').to_string());
    parts
}

impl Live for Canvas {
    fn missing(&self) -> Option<String> {
        self.home.refused().err()
    }

    fn stands(&self) -> bool {
        !self.parts().is_empty()
    }

    fn context(&self) -> String {
        let said = |part: &Part| {
            let step = part.step.as_ref().map(|step| format!(", at {step}")).unwrap_or_default();
            // A picture that is its own address is not for words.
            let text = if part.kind == "picture" { part.text.chars().take(120).collect() } else { part.text.clone() };
            format!("### {} ({}{step})\n{text}", part.name, part.kind)
        };
        self.parts().iter().map(said).collect::<Vec<_>>().join("\n")
    }

    /// Only for a canvas nobody has read yet: the file says it better, once it can be read.
    fn replay(&self, messages: &[Message]) {
        if self.canvases.known.lock().unwrap().contains_key(&self.home.folder()) {
            return;
        }
        for called in Called::done(messages, CANVAS) {
            let change = match called.name.as_str() {
                "show" => Canvas::shows,
                "step" => Canvas::steps,
                _ => Canvas::removes,
            };
            // What was right then may not be since the app changed; the part stays as it was.
            if let Ok(changed) = change(self, &called.input) {
                self.know(changed.parts);
            }
        }
    }

    fn refresh(&self) -> Asked<'static, Result<(), String>> {
        // One that has put nothing there is not looked for: no machine is asked to find that out.
        if self.home.is_new() || !self.is_named && self.parts().is_empty() {
            return Box::pin(async { Ok(()) });
        }
        let canvas = self.clone();
        Box::pin(async move {
            let mut now = match canvas.on_file(false).await {
                OnFile::Holds(parts) => parts,
                // (Its pictures are on the machine's disk: they are read once it runs.)
                OnFile::Asleep(parts) => return Ok(parts.into_iter().for_each(|parts| canvas.know(parts))),
                OnFile::IsNotThere => return Ok(()),
                OnFile::NotWhole(problem) | OnFile::Unknown(problem) => return Err(problem),
            };
            // One whose file is gone is shown by its name; it stops nothing else.
            let mut problems = Vec::new();
            for part in &mut now {
                problems.extend(canvas.fetch_picture(part).await.err());
            }
            canvas.know(now);
            if problems.is_empty() { Ok(()) } else { Err(problems.join("\n")) }
        })
    }
}

#[cfg(test)]
mod tests {
    use engine::Role;

    use super::*;
    use crate::stand_in::StandIn;

    fn canvas() -> Canvas {
        let ada = crate::agents::agent(&crate::tests::store(), "chat").map(|chat| EngineSpec { name: "ada".into(), ..chat }).unwrap();
        Canvas::of(&Canvases::as_written(), &Desk::closed(), &ada)
    }

    fn change(canvas: &Canvas, changed: Result<Change, String>) -> Result<String, String> {
        changed.map(|changed| {
            canvas.know(changed.parts);
            changed.said
        })
    }

    /// A call as the engine makes it, in the folder of a stand-in for the machine.
    fn call(machine: &StandIn, canvas: &Canvas, tool: &str, input: &str) -> Result<String, String> {
        let canvas = Canvas { home: canvas.home.behind(&machine.desk), ..canvas.clone() };
        let tool = canvas.artifact().parts.into_iter().find_map(|part| match part {
            ToolPart::Tool(one) if one.name == tool => Some(one),
            _ => None,
        });
        pollster::block_on((tool.unwrap().call)(input)).map(|said| said.words)
    }

    fn refreshed(machine: &StandIn, canvas: &Canvas) -> Result<(), String> {
        pollster::block_on(Canvas { home: canvas.home.behind(&machine.desk), ..canvas.clone() }.refresh())
    }

    #[test]
    fn a_part_is_put_on_changed_in_place_stepped_and_taken_off() {
        let canvas = canvas();
        assert_eq!(change(&canvas, canvas.shows("screens, mockup, <<<\n## list\n- label: One\n>>>")).unwrap(), "screens is on the canvas");
        change(&canvas, canvas.shows("life, flow, a -> b")).unwrap();
        assert_eq!(change(&canvas, canvas.shows("screens, Mockup, \"- label: Two\"")).unwrap(), "screens is changed on the canvas");
        assert_eq!(change(&canvas, canvas.steps("life, 1")).unwrap(), "life is at 1");
        assert_eq!(canvas.context(), "### screens (mockup)\n- label: Two\n### life (flow, at 1)\na -> b");
        assert_eq!(canvas.removes("lives").err().unwrap(), "lives: no part by that name (there are: screens, life)");
        change(&canvas, canvas.removes("screens")).unwrap();
        assert_eq!(canvas.parts().len(), 1);
        assert!(canvas.shows("life, flow, <<<\n# One\n>>>").err().unwrap().contains("starts another part"));
    }

    #[test]
    fn the_file_gives_back_every_part_as_it_was_written() {
        let part = |name: &str, kind: &str, text: &str, step: Option<&str>| Part { name: name.into(), kind: kind.into(), text: text.into(), step: step.map(str::to_string), carries: None };
        let parts = vec![part("screens", "mockup", "## list\n\n- card: Notes\n  - button: Add\n    - shows: add\n\n## add\n- input: Title", Some("add")), part("life", "flow", "person -> page: adds, a note", None)];
        assert_eq!(read(&written(&parts)), parts);
        assert_eq!(read("Nothing here yet.\n"), []);
    }

    #[test]
    fn the_history_gives_the_canvas_back_until_its_file_is_read() {
        let said = |name: &str, input: &str| Message::now(Role::Tool, Called::new(name, input, Ok("done".into())).write());
        let canvas = canvas();
        canvas.replay(&[said("canvas.show", "life, flow, a -> b"), said("canvas.step", "life, 1")]);
        assert_eq!(canvas.context(), "### life (flow, at 1)\na -> b");
        canvas.know(Vec::new());
        canvas.replay(&[said("canvas.show", "life, flow, a -> b")]);
        assert_eq!(canvas.context(), "");
    }

    #[test]
    fn a_change_is_made_to_what_the_file_holds_then_not_to_what_was_known() {
        let (machine, canvas) = (StandIn::new("canvas-edited"), canvas());
        let file = machine.folder("dev/ada").join(FILE);
        assert_eq!(call(&machine, &canvas, "show", "life, flow, a -> b").unwrap(), "life is on the canvas; kept in DESIGN.canvas.md");
        // The person writes in it while the agent answers.
        let edited = std::fs::read_to_string(&file).unwrap().replace("a -> b", "a -> b: asks") + "\n# theirs: flow\nc -> d\n";
        std::fs::write(&file, edited).unwrap();
        call(&machine, &canvas, "step", "life, 1").unwrap();
        call(&machine, &canvas, "show", "things, objects, Day").unwrap();
        let now = std::fs::read_to_string(&file).unwrap();
        for held in ["# life: flow, at 1\na -> b: asks\n", "# theirs: flow\nc -> d\n", "# things: objects\nDay\n"] {
            assert!(now.contains(held), "{held}\n── in ──\n{now}");
        }
        machine.end();
    }

    /// After the chat is cleared and the app started again, nothing is known but what the file says.
    #[test]
    fn a_file_that_is_not_read_whole_is_not_written_over() {
        let (machine, canvas) = (StandIn::new("canvas-long"), canvas());
        call(&machine, &canvas, "show", "life, flow, a -> b").unwrap();
        let file = machine.folder("dev/ada").join(FILE);
        let long = format!("# one: flow\n{}\n# two: flow\nc -> d\n", "a -> b\n".repeat(6_000));
        std::fs::write(&file, &long).unwrap();
        for (tool, input) in [("show", "life, flow, a -> c"), ("step", "life, 1"), ("remove", "life")] {
            let refused = call(&machine, &canvas, tool, input).unwrap_err();
            assert!(refused.starts_with("nothing is changed: DESIGN.canvas.md has more than 40000 letters"), "{tool}: {refused}");
        }
        assert!(refreshed(&machine, &canvas).unwrap_err().contains("more than 40000 letters"));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), long);
        machine.end();
    }

    #[test]
    fn the_canvas_never_grows_past_what_is_read_of_it() {
        let (machine, canvas) = (StandIn::new("canvas-grows"), canvas());
        let text = |name: &str| format!("{name}, flow, <<<\n{}>>>", "a -> b\n".repeat(3_000));
        call(&machine, &canvas, "show", &text("one")).unwrap();
        let refused = call(&machine, &canvas, "show", &text("two")).unwrap_err();
        assert!(refused.contains("40000 is the most"), "{refused}");
        assert_eq!(canvas.parts().len(), 1);
        machine.end();
    }

    #[test]
    fn a_picture_whose_file_is_gone_stops_no_other_change() {
        let (machine, canvas) = (StandIn::new("canvas-picture"), canvas());
        call(&machine, &canvas, "show", "life, flow, a -> b").unwrap();
        let file = machine.folder("dev/ada").join(FILE);
        std::fs::write(&file, std::fs::read_to_string(&file).unwrap() + "\n# home: picture\nshots/home.png\n").unwrap();
        assert!(refreshed(&machine, &canvas).unwrap_err().contains("no picture could be read there"));
        assert_eq!(call(&machine, &canvas, "step", "life, 1").unwrap(), "life is at 1; kept in DESIGN.canvas.md");
        assert!(call(&machine, &canvas, "show", "away, picture, shots/away.png").unwrap_err().contains("no picture could be read there"));
        assert_eq!(canvas.parts().iter().map(|part| part.name.as_str()).collect::<Vec<_>>(), ["life", "home"]);
        machine.end();
    }

    #[test]
    fn a_picture_is_a_file_only_by_its_path() {
        let picture = |text: &str| is_a_file(&Part { kind: "picture".into(), text: text.into(), ..Part::default() });
        assert!(picture("shots/home.PNG") && !picture("data:image/png;base64,AA") && !picture("https://a.b/c.png"));
    }
}
