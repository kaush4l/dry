//! Reads a pet's file (`pet.md`): an outline, as every file in `ui/` is,
//! and after it the drawings, a letter for each cell:
//!
//! ````markdown
//! ## drawings
//! ### tree
//! ```
//! .g.
//! ggg
//! .b.
//! ```
//! ````
//!
//! `.` is clear, `*` is clear and is where puffs come out, any other letter
//! is one of `## pens`. A drawing with more blocks than one moves. What is
//! wrong is said line by line; nothing is guessed.

use super::hooks::{self, Hooks, TEMPLATES, Template};
use super::cat::{Act, Build, Character, Clicked, Coat, Ears, Eyes, Habits, INKS, Looks, Tail, Wears};
use super::scene::{Does, Drawing, Is, Layer, Reacts, Scene};
use super::{Kind, Paint, Pet, Time};
use crate::ui::outline::{self, Line, Outline};
use crate::{ColourToken, Event, Rgba, Setting, TOKENS, TokenId};

/// The most a file may ask for, so a shared one cannot stall the window.
const MOST_CELLS: usize = 64;
const MOST_LAYERS: usize = 24;
const MOST_PICTURES: usize = 16;

/// What is wrong, as it is found.
struct Problems {
    file: String,
    found: Vec<(usize, String)>,
}

impl Problems {
    fn add(&mut self, number: usize, problem: impl Into<String>) {
        self.found.push((number, problem.into()));
    }

    /// `value`, or its problem noted.
    fn take<T>(&mut self, number: usize, value: Result<T, String>) -> Option<T> {
        value.map_err(|problem| self.add(number, problem)).ok()
    }
}

pub fn read(file: &str, text: &str) -> Result<Pet, Vec<String>> {
    let mut problems = Problems { file: file.to_string(), found: Vec::new() };
    let (rest, blocks) = drawings(text, &mut problems);
    let outline = outline::read(&rest);
    problems.found.extend(outline.problems.iter().cloned());
    if outline.about.is_empty() {
        problems.add(1, "say what it is, in words, first");
    }
    let pet = pet(&outline, &blocks, &mut problems);
    match pet {
        Some(pet) if problems.found.is_empty() => Ok(pet),
        _ => {
            problems.found.sort_by_key(|(number, _)| *number);
            Err(problems.found.iter().map(|(number, problem)| format!("{}, line {number}: {problem}", problems.file)).collect())
        }
    }
}

/// A drawing's letters, a list of rows for each of its pictures.
struct Block<'a> {
    name: &'a str,
    number: usize,
    pictures: Vec<Vec<&'a str>>,
}

/// The drawings in `text`, and the text with their lines left blank, so
/// every other line keeps its number.
fn drawings<'a>(text: &'a str, problems: &mut Problems) -> (String, Vec<Block<'a>>) {
    let (mut rest, mut blocks, mut open) = (String::new(), Vec::<Block>::new(), false);
    for (index, line) in text.lines().enumerate() {
        let (number, line) = (index + 1, line.trim_end());
        if line.starts_with("```") {
            open = !open;
            match blocks.last_mut() {
                Some(block) if open => block.pictures.push(Vec::new()),
                None => problems.add(number, "a drawing needs its name above it: `### name`"),
                _ => {}
            }
        } else if open {
            if let Some(picture) = blocks.last_mut().and_then(|block| block.pictures.last_mut()) {
                picture.push(line);
            }
        } else if let Some(name) = line.strip_prefix("### ") {
            blocks.push(Block { name: name.trim(), number, pictures: Vec::new() });
        } else {
            rest.push_str(line);
        }
        rest.push('\n');
    }
    if open {
        problems.add(text.lines().count(), "the last drawing is not closed with ```");
    }
    (rest, blocks)
}

/// The lines of the section `name`; none when it is not there.
fn lines<'a>(outline: &'a Outline, name: &str) -> &'a [Line] {
    outline.sections.iter().find(|section| section.name == name).map_or(&[], |section| &section.lines)
}

/// Every line in `lines` is one of `keys`, once.
fn only(lines: &[Line], keys: &[&str], problems: &mut Problems) {
    for (at, line) in lines.iter().enumerate() {
        if !keys.contains(&line.key.as_str()) {
            problems.add(line.number, format!("`{}`: not something said here ({})", line.key, keys.join(", ")));
        } else if lines[..at].iter().any(|before| before.key == line.key) {
            problems.add(line.number, format!("`{}` is here twice", line.key));
        }
    }
}

/// A number in `range`, as `key` says in `lines`; `or` when it does not.
fn number(lines: &[Line], key: &str, range: std::ops::RangeInclusive<f64>, or: f64, problems: &mut Problems) -> f64 {
    let Some(line) = lines.iter().find(|line| line.key == key) else { return or };
    let read = line.value.as_deref().and_then(|value| value.parse().ok()).filter(|number| range.contains(number));
    problems.take(line.number, read.ok_or_else(|| format!("`{key}`: a number from {} to {}", range.start(), range.end()))).unwrap_or(or)
}

/// `low to high`, or one number for both.
fn span(lines: &[Line], key: &str, or: (f64, f64), problems: &mut Problems) -> (f64, f64) {
    let Some(line) = lines.iter().find(|line| line.key == key) else { return or };
    let value = line.value.as_deref().unwrap_or_default();
    let (low, high) = value.split_once(" to ").unwrap_or((value, value));
    let read = match (low.trim().parse::<f64>(), high.trim().parse::<f64>()) {
        (Ok(low), Ok(high)) if (-64.0..=64.0).contains(&low) && (low..=64.0).contains(&high) => Ok((low, high)),
        _ => Err(format!("`{key}`: cells, `6 to 30` or one number, from -64 to 64")),
    };
    problems.take(line.number, read).unwrap_or(or)
}

fn yes(lines: &[Line], key: &str, problems: &mut Problems) -> bool {
    lines.iter().find(|line| line.key == key).is_some_and(|line| match line.value.as_deref() {
        Some("yes") => true,
        Some("no") => false,
        _ => {
            problems.add(line.number, format!("`{key}`: write yes or no"));
            false
        }
    })
}

/// The one of `all` that `key` names in `lines`; the first when it is not
/// there.
fn one_of<T: Copy + Default>(lines: &[Line], key: &str, all: &[(&str, T)], problems: &mut Problems) -> T {
    some_of(lines, key, all, problems).first().copied().unwrap_or_default()
}

/// Those of `all` that `key` names, with commas between.
fn some_of<T: Copy>(lines: &[Line], key: &str, all: &[(&str, T)], problems: &mut Problems) -> Vec<T> {
    let words: Vec<&str> = all.iter().map(|(word, _)| *word).collect();
    places(lines, key, &words, &format!("one for `{key}`"), problems).into_iter().map(|at| all[at].1).collect()
}

/// The places in `known` of the names `key` gives, with commas between.
fn places(lines: &[Line], key: &str, known: &[&str], what: &str, problems: &mut Problems) -> Vec<usize> {
    let Some(line) = lines.iter().find(|line| line.key == key) else { return Vec::new() };
    let names = line.value.as_deref().unwrap_or_default().split(',').map(str::trim);
    names.filter_map(|name| problems.take(line.number, place(name, known, what))).collect()
}

fn place(name: &str, known: &[&str], what: &str) -> Result<usize, String> {
    known.iter().position(|one| *one == name).ok_or_else(|| format!("`{name}`: not {what} here ({})", known.join(", ")))
}

/// A colour: `#RRGGBB`, or one of the theme's, by its token's name.
fn paint(line: &Line) -> Result<Paint, String> {
    let value = line.value.as_deref().unwrap_or_default();
    if let Some(rgba) = Rgba::parse(value) {
        return Ok(Paint::Own(rgba));
    }
    let token = TOKENS.iter().position(|token| token.name == value && matches!(token.defaults[0], Setting::Colour(_)));
    token.map(|at| Paint::Token(ColourToken(TokenId(at)))).ok_or_else(|| format!("`{}: {value}`: a colour, `#RRGGBB`, or a theme's, `color-accent`", line.key))
}

fn pet(outline: &Outline, blocks: &[Block], problems: &mut Problems) -> Option<Pet> {
    let behaviour = lines(outline, "behaviour");
    let body = behaviour.iter().find(|line| line.key == "body");
    let named: Vec<&str> = match body {
        Some(_) => INKS.iter().map(|(name, _)| *name).collect(),
        None => lines(outline, "colours").iter().map(|line| line.key.as_str()).collect(),
    };
    let instead: Vec<Option<&str>> = match body {
        Some(_) => INKS.iter().map(|(_, instead)| *instead).collect(),
        None => vec![None; named.len()],
    };
    let times = times(outline, &named, &instead, problems);
    let names: Vec<&str> = times.iter().map(|time| time.name.as_str()).collect();
    let mut known = vec!["times", "colours", "behaviour", "hooks"];
    match body {
        Some(_) => known.push("looks"),
        None => known.extend(["place", "pens", "layers", "drawings"]),
    }
    for section in &outline.sections {
        if !known.contains(&section.name.as_str()) && !names.contains(&section.name.as_str()) {
            problems.add(section.number, format!("`## {}`: not a part of a pet ({}, or a time of day)", section.name, known.join(", ")));
        }
    }
    let kind = match body {
        Some(body) => {
            only(behaviour, &["body", "speed", "reach", "naps-after", "stays-put", "when-clicked", "left-alone"], problems);
            if body.value.as_deref() != Some("cat") {
                problems.add(body.number, "`body`: only `cat` so far; a pet with no body says `## layers`");
            }
            let said = lines(outline, "looks");
            only(said, &["size", "coat", "build", "ears", "tail", "eyes", "wears"], problems);
            let looks = Looks {
                size: number(said, "size", 0.5..=3.0, 1.0, problems),
                coat: one_of(said, "coat", Coat::ALL, problems),
                build: one_of(said, "build", Build::ALL, problems),
                ears: one_of(said, "ears", Ears::ALL, problems),
                tail: one_of(said, "tail", Tail::ALL, problems),
                eyes: one_of(said, "eyes", Eyes::ALL, problems),
                wears: one_of(said, "wears", Wears::ALL, problems),
            };
            let plain = Habits::default();
            let habits = Habits {
                speed: number(behaviour, "speed", 40.0..=2000.0, plain.speed, problems),
                reach: number(behaviour, "reach", 14.0..=300.0, plain.reach, problems),
                naps_after: number(behaviour, "naps-after", 1.0..=3600.0, plain.naps_after, problems),
                stays_put: number(behaviour, "stays-put", 0.0..=2000.0, plain.stays_put, problems),
                clicked: one_of(behaviour, "when-clicked", Clicked::ALL, problems),
                acts: some_of(behaviour, "left-alone", Act::ALL, problems),
            };
            let words: Vec<&str> = Act::ALL.iter().map(|(word, _)| *word).collect();
            let act = |name: &str| place(name, &words, "a pose").map(|at| Act::ALL[at].1);
            let hooks = hooks(outline, |template| template.body, act, problems);
            Kind::Cat(Character { looks, habits, hooks })
        }
        None => Kind::Scene(scene(outline, blocks, &named, &names, problems)?),
    };
    Some(Pet { about: outline.about.clone(), times, kind })
}

/// What `## hooks` says: the lines of the template it takes, and its own
/// over them. `does` reads what the pet can do.
fn hooks<T>(outline: &Outline, of: impl Fn(&Template) -> &'static [(&'static str, &'static str)], does: impl Fn(&str) -> Result<T, String>, problems: &mut Problems) -> Hooks<T> {
    let mut all = Hooks::default();
    let written = lines(outline, "hooks");
    for (at, line) in written.iter().enumerate() {
        if written[..at].iter().any(|before| before.key == line.key) {
            problems.add(line.number, format!("`{}` is here twice", line.key));
        }
    }
    if let Some(line) = written.iter().find(|line| line.key == "take") {
        let names: Vec<&str> = TEMPLATES.iter().map(|template| template.name).collect();
        if let Some(at) = problems.take(line.number, place(line.value.as_deref().unwrap_or_default(), &names, "a template")) {
            for (event, value) in of(&TEMPLATES[at]) {
                let hook = Event::named(event).and_then(|event| Ok((event, hooks::read(event, value, &does)?)));
                if let Some((event, hook)) = problems.take(line.number, hook) {
                    all.set(event, hook);
                }
            }
        }
    }
    for line in written.iter().filter(|line| line.key != "take") {
        let value = line.value.as_deref().unwrap_or_default();
        let hook = Event::named(&line.key).and_then(|event| Ok((event, hooks::read(event, value, &does)?)));
        if let Some((event, hook)) = problems.take(line.number, hook) {
            all.set(event, hook);
        }
    }
    all
}

/// The times of its day, each with every colour: those of `## colours`,
/// but for the ones its own section sets. With no `## times`, one for the
/// whole day.
fn times(outline: &Outline, named: &[&str], instead: &[Option<&str>], problems: &mut Problems) -> Vec<Time> {
    let base = lines(outline, "colours");
    only(base, named, problems);
    let mut colours = vec![Paint::Own(Rgba(0xFF)); named.len()];
    for (at, name) in named.iter().enumerate() {
        // Left out, another of them does: one named before it.
        let other = instead[at].and_then(|other| named.iter().position(|name| *name == other));
        match (base.iter().find(|line| line.key == *name), other) {
            (None, Some(other)) => colours[at] = colours[other],
            (None, None) => problems.add(1, format!("`## colours` needs `- {name}: ...`")),
            (Some(line), _) => colours[at] = problems.take(line.number, paint(line)).unwrap_or(colours[at]),
        }
    }
    let mut times: Vec<Time> = Vec::new();
    for line in lines(outline, "times") {
        let from = line.value.as_deref().and_then(|value| value.parse::<f64>().ok()).filter(|hour| (0.0..24.0).contains(hour));
        let Some(from) = problems.take(line.number, from.ok_or_else(|| format!("`{}`: the hour it starts, 0 to 23.9", line.key))) else { continue };
        if times.last().is_some_and(|before| before.from >= from) {
            problems.add(line.number, format!("`{}`: starts after the one above it", line.key));
        }
        let mut own = colours.clone();
        let set = lines(outline, &line.key);
        only(set, named, problems);
        for set in set {
            if let Some(at) = named.iter().position(|name| *name == set.key) {
                own[at] = problems.take(set.number, paint(set)).unwrap_or(own[at]);
            }
        }
        times.push(Time { name: line.key.clone(), from, colours: own });
    }
    if times.is_empty() {
        times.push(Time { name: "day".to_string(), from: 0.0, colours });
    }
    times
}

fn scene(outline: &Outline, blocks: &[Block], colours: &[&str], times: &[&str], problems: &mut Problems) -> Option<Scene> {
    let place = lines(outline, "place");
    only(place, &["height", "cell", "ground"], problems);
    let height = number(place, "height", 16.0..=160.0, 64.0, problems);
    let cell = number(place, "cell", 1.0..=8.0, 2.0, problems);
    let rows = (height / cell).round();
    let ground = number(place, "ground", 1.0..=(rows - 1.0).max(1.0), 4.0, problems).round();

    let pens: Vec<(char, usize)> = lines(outline, "pens")
        .iter()
        .filter_map(|line| {
            let mut letters = line.key.chars();
            let letter = match (letters.next(), letters.next()) {
                (Some(letter), None) => Ok(letter),
                _ => Err(format!("`{}`: a pen is one letter", line.key)),
            };
            let at = self::place(line.value.as_deref().unwrap_or_default(), colours, "a colour");
            Some((problems.take(line.number, letter)?, problems.take(line.number, at)?))
        })
        .collect();
    let drawings: Vec<Drawing> = blocks.iter().filter_map(|block| drawing(block, &pens, problems)).collect();
    let drawn: Vec<&str> = blocks.iter().map(|block| block.name).collect();

    let written = lines(outline, "layers");
    if written.is_empty() {
        problems.add(1, "say `## layers` (land that goes by), or `- body: cat` in `## behaviour`");
    }
    if written.len() > MOST_LAYERS {
        problems.add(written[MOST_LAYERS].number, format!("at most {MOST_LAYERS} layers"));
    }
    let layers: Vec<Layer> = written.iter().filter_map(|line| layer(line, colours, &drawn, times, problems)).collect();

    let behaviour = lines(outline, "behaviour");
    only(behaviour, &["rests-after", "click"], problems);
    let names: Vec<&str> = written.iter().map(|line| line.key.as_str()).collect();
    let mut clicks = Vec::new();
    for line in behaviour.iter().find(|line| line.key == "click").map_or(&[][..], |line| &line.inside) {
        let does = match line.value.as_deref().unwrap_or_default() {
            "next-time" => Ok(Does::NextTime),
            "stop-or-go" => Ok(Does::StopOrGo),
            name => self::place(name, &drawn, "next-time, stop-or-go or a drawing").map(Does::Puff),
        };
        if let (Some(layer), Some(does)) = (problems.take(line.number, self::place(&line.key, &names, "a layer")), problems.take(line.number, does)) {
            // A layer that did not read has its own problem already.
            match layers.iter().find(|read| read.name == names[layer]).map(|layer| &layer.is) {
                Some(Is::Fill { .. } | Is::Ridge { .. }) => problems.add(line.number, format!("`{}`: a click lands on a row or a thing", line.key)),
                _ => clicks.push((layer, does)),
            }
        }
    }
    let rests_after = number(behaviour, "rests-after", 1.0..=86_400.0, 180.0, problems);
    let does = |name: &str| match (Reacts::PACES.iter().find(|(word, _)| *word == name), name.split_once(" from ")) {
        (Some((_, does)), _) => Ok(*does),
        (None, Some((drawing, layer))) => {
            let puff = Reacts::Puff { drawing: self::place(drawing, &drawn, "a drawing")?, layer: self::place(layer, &names, "a layer")? };
            match written.iter().find(|line| line.key == layer).and_then(|line| line.inside.iter().find(|line| line.key == "is")).and_then(|line| line.value.as_deref()) {
                Some("fill" | "ridge") => Err(format!("`{layer}`: a drawing comes out of a row or a thing")),
                _ => Ok(puff),
            }
        }
        _ => Err(format!("`{name}`: not something a scene does ({}, or `smoke from train`: a drawing, from a layer)", Reacts::PACES.map(|(word, _)| word).join(", "))),
    };
    let hooks = hooks(outline, |template| template.scene, does, problems);
    // With a mistake anywhere the places above may not match: no scene.
    problems.found.is_empty().then_some(Scene { height: height as f32, cell: cell as f32, ground: ground as i64, drawings, layers, clicks, hooks, rests_after })
}

fn drawing(block: &Block, pens: &[(char, usize)], problems: &mut Problems) -> Option<Drawing> {
    let number = block.number;
    let (w, h) = block.pictures.first().map_or((0, 0), |rows| (rows.iter().map(|row| row.chars().count()).max().unwrap_or(0), rows.len()));
    if !outline::is_name(block.name) {
        problems.add(number, format!("`{}`: a name is lower-case letters, digits and dashes", block.name));
    }
    if w == 0 || w > MOST_CELLS || h > MOST_CELLS || block.pictures.len() > MOST_PICTURES {
        problems.add(number, format!("`{}`: 1 to {MOST_PICTURES} pictures, each 1 to {MOST_CELLS} cells across and down", block.name));
        return None;
    }
    let mut vent = None;
    let mut pictures = Vec::new();
    for rows in &block.pictures {
        if rows.len() != h || rows.iter().any(|row| row.chars().count() > w) {
            problems.add(number, format!("`{}`: its pictures are not all one size", block.name));
        }
        let mut cells = vec![None; w * h];
        for (y, row) in rows.iter().take(h).enumerate() {
            for (x, letter) in row.chars().take(w).enumerate() {
                match pens.iter().find(|(pen, _)| *pen == letter) {
                    Some((_, ink)) => cells[y * w + x] = Some(*ink),
                    None if letter == '*' => vent = vent.or(Some((x, y))),
                    None if letter == '.' => {}
                    None => problems.add(number, format!("`{}`: `{letter}` is not one of `## pens`", block.name)),
                }
            }
        }
        pictures.push(cells);
    }
    Some(Drawing { name: block.name.to_string(), w, h, pictures, vent })
}

fn layer(line: &Line, colours: &[&str], drawn: &[&str], times: &[&str], problems: &mut Problems) -> Option<Layer> {
    let said = &line.inside;
    let is = said.iter().find(|line| line.key == "is").and_then(|line| line.value.as_deref()).unwrap_or_default();
    let own: &[&str] = match is {
        "fill" => &["colours", "ground"],
        "ridge" => &["colour", "edge", "height", "long", "sharp", "speed"],
        "row" => &["draws", "every", "up", "even", "speed"],
        "thing" => &["draws", "across", "up", "puffs", "every"],
        other => {
            problems.add(line.number, format!("`{}`: `is: {other}`: fill, ridge, row or thing", line.key));
            return None;
        }
    };
    only(said, &[&["is", "only"], own].concat(), problems);
    let before = problems.found.len();
    let some = |key: &str, known: &[&str], what: &str, problems: &mut Problems| {
        let places = places(said, key, known, what, problems);
        if places.is_empty() && problems.found.len() == before {
            problems.add(line.number, format!("`{}` needs `- {key}: ...`", line.key));
        }
        places
    };
    let is = match is {
        "fill" => Is::Fill { inks: some("colours", colours, "a colour", problems), ground: yes(said, "ground", problems) },
        "ridge" => Is::Ridge {
            ink: *some("colour", colours, "a colour", problems).first()?,
            edge: places(said, "edge", colours, "a colour", problems).first().copied(),
            height: span(said, "height", (4.0, 16.0), problems),
            long: number(said, "long", 4.0..=2000.0, 80.0, problems),
            sharp: yes(said, "sharp", problems),
        },
        "row" => Is::Row {
            draws: some("draws", drawn, "a drawing", problems),
            every: number(said, "every", 2.0..=2000.0, 20.0, problems),
            up: span(said, "up", (0.0, 0.0), problems),
            even: yes(said, "even", problems),
        },
        _ => Is::Thing {
            draws: some("draws", drawn, "a drawing", problems),
            across: number(said, "across", 0.0..=100.0, 0.0, problems),
            up: span(said, "up", (0.0, 0.0), problems).0,
            puffs: places(said, "puffs", drawn, "a drawing", problems).first().map(|&drawing| (drawing, number(said, "every", 0.2..=600.0, 1.0, problems))),
        },
    };
    let shows = said.iter().any(|line| line.key == "only").then(|| places(said, "only", times, "a time of day", problems));
    Some(Layer { name: line.key.clone(), is, speed: number(said, "speed", 0.0..=200.0, 0.0, problems), only: shows })
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAT: &str = "A cat.\n\n## colours\n- fur: color-accent\n- outline: #FFFFFF\n- far: #B4532A\n- heart: color-error\n\n## behaviour\n- body: cat\n- speed: 200\n";

    #[test]
    fn a_cat_is_its_colours_and_its_habits() {
        let pet = read("cat.md", CAT).unwrap();
        assert_eq!(pet.kind, Kind::Cat(Character { habits: Habits { speed: 200.0, ..Habits::default() }, ..Character::default() }));
        assert!(matches!(pet.times[0].colours[..], [Paint::Token(_), Paint::Own(Rgba(0xFFFF_FFFF)), Paint::Own(_), Paint::Token(_), ..]));
        // What it leaves out takes another's: its marks, those of its far side.
        assert_eq!(pet.times[0].colours[4], pet.times[0].colours[2]);
        assert_eq!((pet.about.as_str(), pet.lane()), ("A cat.", None));
    }

    #[test]
    fn a_mistake_names_its_line() {
        let wrong = |from: &str, to: &str| read("cat.md", &CAT.replace(from, to)).unwrap_err();
        assert_eq!(wrong("body: cat", "body: dog"), ["cat.md, line 10: `body`: only `cat` so far; a pet with no body says `## layers`"]);
        assert_eq!(wrong("speed: 200", "speed: 9000"), ["cat.md, line 11: `speed`: a number from 40 to 2000"]);
        assert_eq!(wrong("color-accent", "size-gap"), ["cat.md, line 4: `fur: size-gap`: a colour, `#RRGGBB`, or a theme's, `color-accent`"]);
        assert_eq!(wrong("- far: #B4532A\n", ""), ["cat.md, line 1: `## colours` needs `- far: ...`"]);

        let land = "Land.\n## place\n- height: 20\n## colours\n- sky: #FFFFFF\n## pens\n- s: sky\n## layers\n- trees\n  - is: row\n  - draws: tree\n## drawings\n### tree\n```\ns\n```\n";
        assert!(read("land.md", land).is_ok());
        let wrong = |from: &str, to: &str| read("land.md", &land.replace(from, to)).unwrap_err();
        assert_eq!(wrong("draws: tree", "draws: bush"), ["land.md, line 11: `bush`: not a drawing here (tree)"]);
        assert_eq!(wrong("is: row", "is: hill"), ["land.md, line 9: `trees`: `is: hill`: fill, ridge, row or thing"]);
        // A layer that cannot be read is said once, not again at its click.
        let journey = crate::pet::shipped("journey").unwrap();
        assert_eq!(read("j.md", &journey.replacen("is: ridge", "is: hill", 1)).unwrap_err().len(), 1);
        assert_eq!(wrong("```\ns\n", "```\nsx\n"), ["land.md, line 13: `tree`: `x` is not one of `## pens`"]);
        assert_eq!(wrong("## layers\n- trees\n  - is: row\n  - draws: tree\n", ""), ["land.md, line 1: say `## layers` (land that goes by), or `- body: cat` in `## behaviour`"]);
    }

    #[test]
    fn a_mistake_in_a_hook_names_its_line_and_what_there_is() {
        let cat = crate::pet::shipped("cat").unwrap();
        let read = |hooks: &str| {
            let text = format!("{}## hooks\n{hooks}\n", cat.split("## hooks").next().unwrap());
            let line = text.lines().count();
            crate::pet::Pet::read("cat.md", &text).map_err(|problems| problems.join("\n").replace(&format!("line {line}"), "line LAST"))
        };
        assert!(read("- sneezing: hop").unwrap_err().starts_with("cat.md, line LAST: `sneezing`: not an event (pointer-near, "));
        assert!(read("- asked: fly").unwrap_err().starts_with("cat.md, line LAST: `fly`: not a pose here (wash, yawn, "));
        assert!(read("- take: grumpy").unwrap_err().ends_with("`grumpy`: not a template here (calm, playful, observer)"));
        assert_eq!(read("- asked: hop\n- asked: look").unwrap_err(), "cat.md, line LAST: `asked` is here twice");
        assert!(read("- take: calm\n- waiting: nothing").is_ok_and(|pet| pet.has_hooks()));
        assert!(read("- asked: nothing").is_ok_and(|pet| !pet.has_hooks()));
    }

    #[test]
    fn every_template_reads_for_a_cat_and_for_a_scene() {
        for name in ["cat", "journey"] {
            for template in TEMPLATES {
                let text = crate::pet::shipped(name).unwrap().replace("- take: playful", &format!("- take: {}", template.name));
                assert!(crate::pet::Pet::read(name, &text).is_ok_and(|pet| pet.has_hooks()), "{name}: {}", template.name);
            }
        }
    }

    #[test]
    fn the_guides_whole_pet_reads() {
        let guide = include_str!("../../../../docs/pets.md");
        let snail = guide.split("````markdown\n").nth(1).and_then(|rest| rest.split("````").next()).unwrap();
        assert!(crate::pet::Pet::read("snail", snail).is_ok_and(|pet| pet.has_hooks() && pet.lane() == Some(60.0)));
    }
}
