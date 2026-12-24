//! What the pages and the components save records of: by a form, a value changed in place, a button
//! or a route. One of the app's own objects stands for a tool, so whoever says what a file may do
//! asks this beside `Ui::calls`.
//!
//! ```text
//! pages/home.md ─► each outermost element ─► its forms, and its calls with what a route adds
//!                     └► Save { the file, the object, the element as it is written }
//! ```
//!
//! The outermost element is what a person sees around the control: its title, what it warns of. Two
//! versions of a file are compared by it, so that the same control in other words is another one.

use super::check::{self, Placed};
use super::{Call, Given, Ui, fill};

/// One element of a file that saves records of an object.
#[derive(Clone, Debug, PartialEq)]
pub struct Save {
    /// `pages/home.md`.
    pub file: String,
    /// The object; none when the file does not say which: a record fills it in, or whoever calls.
    pub object: Option<String>,
    /// All of the element, wherever it is in the file, and what a press on it calls. A route has none.
    element: Option<Placed>,
    calls: Vec<Call>,
}

pub(super) fn every(ui: &Ui) -> Vec<Save> {
    let mut saves = Vec::new();
    for page in &ui.read.pages {
        saves.extend(of_file(ui, &format!("pages/{}.md", page.name), &page.placed));
    }
    for component in &ui.read.components {
        saves.extend(of_file(ui, &format!("components/{}.md", component.name), &component.layout));
    }
    for page in &ui.pages {
        for route in page.routes() {
            let object = saved_to(&route.call);
            saves.extend(object.map(|object| Save { file: format!("pages/{}.md", page.name), object, element: None, calls: vec![route.call.clone()] }));
        }
    }
    saves
}

fn of_file(ui: &Ui, file: &str, placed: &[Placed]) -> Vec<Save> {
    placed.iter().flat_map(|element| of_element(ui, file, element)).collect()
}

/// One for each object the element saves to.
fn of_element(ui: &Ui, file: &str, element: &Placed) -> Vec<Save> {
    let (mut forms, mut calls) = (Vec::new(), Vec::new());
    collect(std::slice::from_ref(element), &mut forms, &mut calls);
    let calls: Vec<Call> = calls.into_iter().map(|call| with_its_route(ui, call)).collect();
    let mut objects: Vec<Option<String>> = forms.into_iter().map(Some).chain(calls.iter().filter_map(saved_to)).collect();
    objects.sort();
    objects.dedup();
    let save = |object| Save { file: file.to_string(), object, element: Some(wherever_it_is(element)), calls: calls.clone() };
    objects.into_iter().map(save).collect()
}

/// The objects of the forms in `placed`, and its calls; those of a component put there too, for the
/// object it shows.
fn collect(placed: &[Placed], forms: &mut Vec<String>, calls: &mut Vec<Call>) {
    calls.extend(fill::own_calls(placed));
    for one in check::everything(placed) {
        forms.extend(one.fills.as_ref().map(|fills| fills.object.clone()));
        if let Some(shows) = &one.shows {
            collect(&shows.layout, forms, calls);
        }
    }
}

/// The call as it is made: of a page's route, the tool behind it, with what the route fixes.
fn with_its_route(ui: &Ui, call: Call) -> Call {
    let same = |one: &str, other: &str| one.replace('-', "_") == other.replace('-', "_");
    let Some((page, name)) = call.tool.rsplit_once('/') else { return call };
    let page = ui.pages.iter().find(|one| same(&one.name, page));
    let Some(route) = page.and_then(|page| page.routes().iter().find(|route| same(&route.name, name))) else { return call };
    let with = route.call.with.iter().chain(call.with.iter()).cloned().collect();
    Call { tool: route.call.tool.clone(), with }
}

/// The object this call saves a record of, none inside when that is not said; of another tool, none.
fn saved_to(call: &Call) -> Option<Option<String>> {
    if call.tool.replace('-', "_") != "save_data" {
        return None;
    }
    let mut places = call.with.iter().filter(|(name, _)| &**name == "place").map(|(_, given)| given);
    let object = match (places.next(), places.next()) {
        // (`{target}`: a record's value, read here with no record.)
        (Some(Given::Words(object)), None) if !object.contains('{') => Some(object.to_string()),
        _ => None,
    };
    Some(object)
}

/// The element without what says where it is: another line above it does not make it another.
fn wherever_it_is(element: &Placed) -> Placed {
    let mut element = element.clone();
    (element.id, element.number) = (String::new(), 0);
    element.calls.iter_mut().for_each(|(_, called)| called.number = 0);
    element.elements = element.elements.iter().map(wherever_it_is).collect();
    for part in &mut element.parts {
        part.elements = part.elements.iter().map(wherever_it_is).collect();
        part.call.iter_mut().for_each(|called| called.number = 0);
    }
    if let Some(shows) = &mut element.shows {
        shows.layout = shows.layout.iter().map(wherever_it_is).collect();
    }
    element
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::File;

    fn saves(pages: &[(&str, &str)]) -> Vec<Save> {
        let file = |(name, text): &(&str, &str)| File { folder: "pages".into(), name: name.to_string(), text: text.to_string() };
        let (ui, problems) = Ui::with(&pages.iter().map(file).collect::<Vec<File>>(), &crate::ui::LANGUAGES[0]);
        assert!(problems.is_empty(), "{problems:?}");
        every(&ui).into_iter().filter(|save| pages.iter().any(|(name, _)| save.file == format!("pages/{name}.md"))).collect()
    }

    fn objects(pages: &[(&str, &str)]) -> Vec<Option<String>> {
        saves(pages).into_iter().map(|save| save.object).collect()
    }

    #[test]
    fn a_button_saves_to_the_place_it_gives_the_route_or_the_route_fixes() {
        let given = "## content\n- button: Go\n  - call: a/keep-it\n    - place: projects\n";
        let route = "## api\n- keep-it: save-data\n\n## content\n- label: Hi\n";
        assert_eq!(objects(&[("a", route), ("b", given)]), [Some("projects".to_string()), None], "the route by itself does not say where");
        let fixes = "## api\n- keep-it: save-data\n  - place: projects\n\n## content\n- button: Go\n  - call: a/keep-it\n";
        assert_eq!(objects(&[("a", fixes)]), [Some("projects".to_string()), Some("projects".to_string())]);
        assert!(objects(&[("a", "## content\n- button: Dark\n  - call: set-preferences\n    - variation: dark\n")]).is_empty());
    }

    #[test]
    fn an_element_is_the_same_in_another_line_and_another_in_other_words() {
        let card = "- card: Speed\n  - setting: Theme\n    - about: Its colours\n    - change: preferences.theme\n";
        let of = |text: String| saves(&[("a", &text)]);
        let first = of(format!("## content\n{card}"));
        assert_eq!(first.len(), 1);
        assert_eq!(first, of(format!("## content\n- label: Hello\n- label: You\n{card}")));
        assert_ne!(first, of(format!("## content\n{}", card.replace("Its colours", "Its sizes"))));
    }
}
