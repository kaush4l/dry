//! objects.rs: the kind `objects`: each thing the app is to keep, its fields under it, and which
//! field is another thing (`- owner: -> Person`), drawn as cards with arrows between them.

use chat::canvas::Part;
use gpui::{AnyElement, App, Window};

use super::graph::{self, Card, Drawing, Line};
use super::run::Run;
use crate::chat::ink::Ink;
use crate::components::Typed;

const MOST: usize = 12;
/// As many as a flow has steps: past that nobody follows an arrow, and laying them out takes long.
const MOST_ARROWS: usize = 24;
const MOST_FIELDS: usize = 24;

#[derive(Debug, PartialEq)]
struct Object {
    name: String,
    fields: Vec<(String, String)>,
}

pub fn check(text: &str) -> Result<(), String> {
    let objects = read(text)?;
    if objects.len() > MOST {
        return Err(format!("{} objects are too many to read: at most {MOST}", objects.len()));
    }
    if let Some(object) = objects.iter().find(|object| object.fields.len() > MOST_FIELDS) {
        return Err(format!("{}: {} fields are too many to read: at most {MOST_FIELDS}. Show the ones that matter", object.name, object.fields.len()));
    }
    let arrows = objects.iter().flat_map(|object| &object.fields).filter(|(_, kind)| points_to(kind).is_some()).count();
    if arrows > MOST_ARROWS {
        return Err(format!("{arrows} fields that are another object are too many to follow: at most {MOST_ARROWS}"));
    }
    let names: Vec<&str> = objects.iter().map(|object| object.name.as_str()).collect();
    for object in &objects {
        if names.iter().filter(|name| **name == object.name).count() > 1 {
            return Err(format!("{}: named twice", object.name));
        }
        for (field, target) in object.fields.iter().filter_map(|(field, kind)| Some((field, points_to(kind)?))) {
            if !names.contains(&target) {
                return Err(format!("{}, {field}: there is no object {target} (there are: {})", object.name, names.join(", ")));
            }
        }
    }
    Ok(())
}

fn read(text: &str) -> Result<Vec<Object>, String> {
    let mut objects: Vec<Object> = Vec::new();
    for (number, line) in text.lines().enumerate().filter(|(_, line)| !line.trim().is_empty() && !line.starts_with("```")) {
        let is_a_field = line.starts_with(char::is_whitespace) || line.starts_with("- ");
        let line = line.trim().trim_start_matches("- ").trim_start_matches("## ").trim();
        match (is_a_field, objects.last_mut()) {
            (true, Some(object)) => {
                let (field, kind) = line.split_once(':').unwrap_or((line, ""));
                object.fields.push((field.trim().to_string(), kind.trim().replace('→', "->")));
            }
            (true, None) => return Err(format!("line {}: `{line}` is a field of nothing: first the object's name on a line of its own, then its fields, `- name: text`", number + 1)),
            (false, _) => objects.push(Object { name: line.split(':').next().unwrap_or(line).trim().to_string(), fields: Vec::new() }),
        }
    }
    if objects.is_empty() { Err("no objects: write a name on a line of its own, then its fields, `- name: text`".to_string()) } else { Ok(objects) }
}

/// The object a field is: `-> Person`, `list of -> Day`.
fn points_to(kind: &str) -> Option<&str> {
    kind.split_once("->").map(|(_, name)| name.split(',').next().unwrap_or(name).trim())
}

pub fn draw(id: &str, part: &Part, _: &Run, kept: &mut Typed, ink: &Ink, window: &mut Window, cx: &mut App) -> AnyElement {
    let objects = read(&part.text).unwrap_or_default();
    let mut lines = Vec::new();
    for (from, object) in objects.iter().enumerate() {
        for (field, target) in object.fields.iter().filter_map(|(field, kind)| Some((field, points_to(kind)?))) {
            // One that points to itself (a parent) is told by its field alone.
            let to = objects.iter().position(|object| object.name == target).filter(|to| *to != from);
            lines.extend(to.map(|to| Line { from, to, words: field.clone(), number: None }));
        }
    }
    let cards = objects.into_iter().map(|object| Card { title: object.name, lines: object.fields.into_iter().map(|(field, kind)| (field, kind.replace("->", "→"))).collect(), ..Card::default() }).collect();
    graph::draw(id, &Drawing { cards, lines, marked: None }, kept, ink, window, cx)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(target_family = "wasm")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    #[test]
    fn an_object_is_a_name_and_its_fields_and_a_field_may_be_another() {
        let objects = read("Habit: done every day\n- name: text\n  - days: list of -> Day\n\n## Day\n- date: date").unwrap();
        assert_eq!(objects.iter().map(|object| (object.name.as_str(), object.fields.len())).collect::<Vec<_>>(), [("Habit", 2), ("Day", 1)]);
        assert_eq!(points_to(&objects[0].fields[1].1), Some("Day"));
        assert_eq!(check("Habit\n- owner: -> Person").unwrap_err(), "Habit, owner: there is no object Person (there are: Habit)");
        assert!(check("- name: text").unwrap_err().contains("a field of nothing"));
        assert_eq!(check("Day\nDay").unwrap_err(), "Day: named twice");
    }

    #[test]
    fn more_than_can_be_read_or_laid_out_is_refused() {
        let object = |name: &str, field: &str, times: usize| format!("{name}\n{}", field.repeat(times));
        assert_eq!(check(&object("Day", "- name: text\n", 2_000)).unwrap_err(), "Day: 2000 fields are too many to read: at most 24. Show the ones that matter");
        let arrows = object("A", "- a: -> B\n", 13) + &object("B", "- b: -> A\n", 12);
        assert_eq!(check(&arrows).unwrap_err(), "25 fields that are another object are too many to follow: at most 24");
        assert_eq!(check(&(object("A", "- a: -> B\n", 12) + &object("B", "- b: -> A\n", 12))), Ok(()));
    }
}
