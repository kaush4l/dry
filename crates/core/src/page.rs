//! The page: what the main page shows, in order. Each component on it has
//! an id, names which component it is (`input`), and carries its data as
//! text (`placeholder = "Your name"`). In a file, one section per component,
//! and the section's header is the component:
//!
//! ```markdown
//! ## card
//! - title: Main page
//! - text: Words.
//!
//! ## input
//! - placeholder: Your name
//!
//! ## card
//! - text: A second card, with no title.
//! ```
//!
//! The same component may come as often as the page needs it, and the
//! sections show in file order. A component may name where on the page it
//! sits (`- region: left`); left out, it sits in the content.
//!
//! The id is how the app tells one component from another (what is typed in
//! an input stays with it, a tool changes one by it). A component with no
//! `- id: name` line gets `<component>-<n>`: `card-1`, `card-2`, by order
//! among that component, skipping any id a section writes itself. A page
//! written back has an `id` line only where reading would not give the
//! same id.
//!
//! The older form still reads: a section with a `component` line, its header
//! the id (TOML pages are written so: `[name]` and `component = "input"`).
//!
//! The page holds names, as written. Which components the app has, and
//! which data each takes, is the app's to say: it draws them.

use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value};

use crate::Document;
use crate::format::header_of;

/// Every component on the page, in the order shown.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page {
    pub components: Vec<Placed>,
    /// What the source held that is not part of a page, one line each.
    pub notes: Vec<String>,
}

/// One component on the page.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    /// Its id on the page, unique there.
    pub id: String,
    /// Which component it is, e.g. `input`.
    pub component: String,
    /// Its data, `key, value`, in the order kept.
    pub data: Vec<(String, String)>,
    /// Where on the page it sits.
    pub region: Region,
}

/// Where on the page a component sits. The page is the frame every
/// component has too: a header row, then the left, content and right
/// columns side by side, then a footer row.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Region {
    /// The row along the top.
    Header,
    /// The column before the content.
    Left,
    /// The middle column; where a component sits when it names none.
    #[default]
    Content,
    /// The column after the content.
    Right,
    /// The row along the bottom.
    Footer,
}

impl Region {
    /// Every region, in the order the page lays them out.
    pub const ALL: [Region; 5] = [Region::Header, Region::Left, Region::Content, Region::Right, Region::Footer];

    /// Its name in a file and in a tool's arguments.
    pub fn name(self) -> &'static str {
        match self {
            Region::Header => "header",
            Region::Left => "left",
            Region::Content => "content",
            Region::Right => "right",
            Region::Footer => "footer",
        }
    }

    /// The region with this name; the refusal lists the names there are.
    pub fn from_name(name: &str) -> Result<Region, String> {
        Region::ALL
            .into_iter()
            .find(|region| region.name() == name)
            .ok_or_else(|| format!("{name}: not a region (header, left, content, right, footer)"))
    }
}

impl Placed {
    /// The value of `key` in its data; empty when it has none.
    pub fn data(&self, key: &str) -> &str {
        self.data.iter().find(|(k, _)| k == key).map_or("", |(_, value)| value)
    }
}

/// One section of the tree, read, before its id is known.
struct Written {
    component: String,
    /// The id the section writes: an `id` line, or an old-form header.
    id: Option<String>,
    region: Region,
    data: Vec<(String, String)>,
}

impl Document for Page {
    /// The page keeps a component twice (`## card` for each card).
    const REPEATS_SECTIONS: bool = true;

    /// Each section of the tree is a component. Its header, kept in the
    /// tree as the key (`card`, then `card#2`), says which; the older form
    /// has a `component` line and the key is its id. Anything that is not
    /// part of a page is noted, and the rest still reads.
    fn from_tree(tree: Value) -> Page {
        let mut page = Page::default();
        let Value::Object(sections) = tree else { return page };
        let mut written: Vec<Written> = Vec::new();
        for (key, section) in sections {
            let Value::Object(pairs) = section else {
                page.notes.push(format!("{key}: not used; a page holds components"));
                continue;
            };
            let header = header_of(&key).to_string();
            let (mut old_component, mut id, mut region, mut data) = (None, None, Ok(Region::Content), Vec::new());
            for (name, value) in pairs {
                let Value::String(value) = value else {
                    page.notes.push(format!("[{key}] {name}: not text, so not used"));
                    continue;
                };
                match name.as_str() {
                    "component" => old_component = Some(value),
                    "id" if value == crate::plain(&value) && !value.is_empty() => id = Some(value),
                    "id" => page.notes.push(format!("[{key}] id: {value:?} is not letters a-z, digits and dashes, so not used")),
                    "region" => region = Region::from_name(&value),
                    _ => data.push((name, value)),
                }
            }
            // The older form: the header is the id, unless the section says one.
            let component = match old_component {
                Some(component) => {
                    id = id.or(Some(header));
                    component
                }
                None => header,
            };
            // A region the app lacks leaves the component out: shown in some
            // other place, it would sit where its file never put it.
            match region {
                Err(refusal) => page.notes.push(format!("[{key}] {refusal}")),
                Ok(region) => written.push(Written { component, id, region, data }),
            }
        }
        // An id written twice: the first keeps it.
        let mut seen: HashSet<String> = HashSet::new();
        written.retain(|one| match &one.id {
            Some(id) if !seen.insert(id.clone()) => {
                page.notes.push(format!("[{id}]: twice; the first is kept"));
                false
            }
            _ => true,
        });
        let components: Vec<&str> = written.iter().map(|one| one.component.as_str()).collect();
        let own: Vec<Option<String>> = written.iter().map(|one| one.id.clone()).collect();
        let ids = assign(&components, &own);
        for (one, id) in written.into_iter().zip(ids) {
            page.components.push(Placed { id, component: one.component, data: one.data, region: one.region });
        }
        page
    }

    /// One section per component, in order, keyed by its header (`card`,
    /// then `card#2`): `id` first, only where reading would not give it,
    /// then its region when it is not the content, then its data.
    fn to_tree(&self) -> Value {
        let written = self.ids_to_write();
        let mut sections = Map::new();
        for (placed, write_id) in self.components.iter().zip(written) {
            let mut pairs = Map::new();
            if write_id {
                pairs.insert("id".to_string(), Value::String(placed.id.clone()));
            }
            if placed.region != Region::Content {
                pairs.insert("region".to_string(), Value::String(placed.region.name().to_string()));
            }
            for (key, value) in &placed.data {
                pairs.insert(key.clone(), Value::String(value.clone()));
            }
            // The second `card` and later: `card#2`, the first number that is free.
            let mut key = placed.component.clone();
            let mut number = 1;
            while sections.contains_key(&key) {
                number += 1;
                key = format!("{}#{number}", placed.component);
            }
            sections.insert(key, Value::Object(pairs));
        }
        Value::Object(sections)
    }

    fn notes(&mut self) -> &mut Vec<String> {
        &mut self.notes
    }
}

/// The ids of components in order: the one a section writes, or else
/// `<component>-<n>`, counting that component's sections without an id and
/// skipping every id written anywhere.
fn assign(components: &[&str], own: &[Option<String>]) -> Vec<String> {
    let written: HashSet<&str> = own.iter().flatten().map(String::as_str).collect();
    let mut counts: HashMap<&str, usize> = HashMap::new();
    let mut ids = Vec::new();
    for (component, own) in components.iter().zip(own) {
        if let Some(id) = own {
            ids.push(id.clone());
            continue;
        }
        let count = counts.entry(component).or_insert(0);
        let id = loop {
            *count += 1;
            let id = format!("{component}-{count}");
            if !written.contains(id.as_str()) {
                break id;
            }
        };
        ids.push(id);
    }
    ids
}

impl Page {
    /// The components that sit in `region`, in the order shown.
    pub fn in_region(&self, region: Region) -> impl Iterator<Item = &Placed> {
        self.components.iter().filter(move |placed| placed.region == region)
    }

    /// Which components need an `id` line when written: those whose id
    /// reading would not give back. (Each id written can shift what the
    /// others derive, as it is skipped, so it is worked out until reading
    /// gives every id back.)
    fn ids_to_write(&self) -> Vec<bool> {
        let components: Vec<&str> = self.components.iter().map(|placed| placed.component.as_str()).collect();
        let mut written = vec![false; self.components.len()];
        loop {
            let own: Vec<Option<String>> = self.components.iter().zip(&written).map(|(placed, &write)| write.then(|| placed.id.clone())).collect();
            let derived = assign(&components, &own);
            // One at a time, the first that differs: writing it may already
            // put the ones after it right.
            let wrong = self.components.iter().zip(derived).position(|(placed, id)| id != placed.id);
            match wrong {
                Some(index) => written[index] = true,
                None => return written,
            }
        }
    }

    /// Whether a component with this id is on the page.
    pub fn has(&self, id: &str) -> bool {
        self.components.iter().any(|placed| placed.id == id)
    }

    /// Put `placed` on the page: in place of the component with its id, or
    /// last. True when it replaced one.
    pub fn place(&mut self, placed: Placed) -> bool {
        match self.components.iter_mut().find(|old| old.id == placed.id) {
            Some(old) => {
                *old = placed;
                true
            }
            None => {
                self.components.push(placed);
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn card(id: &str) -> Placed {
        Placed { id: id.to_string(), component: "card".to_string(), data: vec![("text".to_string(), "Words.".to_string())], region: Region::Content }
    }

    fn input(id: &str, placeholder: &str) -> Placed {
        Placed {
            id: id.to_string(),
            component: "input".to_string(),
            data: vec![("placeholder".to_string(), placeholder.to_string())],
            region: Region::Content,
        }
    }

    #[test]
    fn a_page_reads_its_components_in_order() {
        let page = Page::from_file(
            "page.toml",
            "[name]\ncomponent = \"input\"\nplaceholder = \"Your name\"\n\n[city]\ncomponent = \"input\"\n",
        )
        .unwrap();
        let ids: Vec<&str> = page.components.iter().map(|placed| placed.id.as_str()).collect();
        assert_eq!(ids, ["name", "city"]);
        assert_eq!(page.components[0].data("placeholder"), "Your name");
        assert_eq!(page.components[1].data("placeholder"), "");
        assert!(page.notes.is_empty());
    }

    #[test]
    fn a_page_notes_what_it_cannot_show() {
        // The older form, with a header written twice: the first keeps the id.
        let page = Page::from_file(
            "page.md",
            "# Mine\n\n## city\n- component: input\n\n## note\n- text: hi\n\n## city\n- component: input\n\n## odd\n- component: tag\n- region: middle\n",
        )
        .unwrap();
        let shown: Vec<(&str, &str)> = page.components.iter().map(|placed| (placed.id.as_str(), placed.component.as_str())).collect();
        // `note` is a header like any other: the component `note`, which the app is to find it does not have.
        assert_eq!(shown, [("city", "input"), ("note-1", "note")]);
        assert_eq!(
            page.notes,
            ["name: not used; a page holds components", "[odd] middle: not a region (header, left, content, right, footer)", "[city]: twice; the first is kept"]
        );
    }

    /// The ids and components of a page, in order.
    fn shown(page: &Page) -> Vec<(&str, &str)> {
        page.components.iter().map(|placed| (placed.id.as_str(), placed.component.as_str())).collect()
    }

    const REPEATED: &str = "## card\n- title: Main page\n- text: One.\n\n## input\n- placeholder: Your name\n\n## card\n- text: Two, with no title.\n\n## tag\n- text: x\n\n## card\n- text: Three.\n";

    #[test]
    fn a_header_is_the_component_and_it_may_come_again_in_order() {
        let page = Page::from_file("page.md", REPEATED).unwrap();
        assert!(page.notes.is_empty(), "{:?}", page.notes);
        assert_eq!(shown(&page), [("card-1", "card"), ("input-1", "input"), ("card-2", "card"), ("tag-1", "tag"), ("card-3", "card")]);
        assert_eq!(page.components[0].data, [("title".to_string(), "Main page".to_string()), ("text".to_string(), "One.".to_string())]);
        assert_eq!(page.components[2].data("title"), "");
        // Content is where each sits, and the content shows in file order.
        let content: Vec<&str> = page.in_region(Region::Content).map(|placed| placed.id.as_str()).collect();
        assert_eq!(content, ["card-1", "input-1", "card-2", "tag-1", "card-3"]);
    }

    #[test]
    fn repeats_and_their_order_survive_markdown_toml_and_the_tree() {
        let page = Page::from_file("page.md", REPEATED).unwrap();
        for file_name in crate::format::file_names("page") {
            let text = page.to_file(&file_name).unwrap();
            let again = Page::from_file(&file_name, &text).unwrap();
            assert_eq!(again, page, "{file_name}:\n{text}");
        }
        // Markdown writes the new form: no ids, a header per component.
        let text = page.to_file("page.md").unwrap();
        assert_eq!(text.matches("## card").count(), 3);
        assert!(!text.contains("- id:") && !text.contains("- component:"), "{text}");
        // The tree a database keeps holds each one, in order, and reads back.
        let tree = page.to_tree();
        let keys: Vec<&str> = tree.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(keys, ["card", "input", "card#2", "tag", "card#3"]);
        let kept = serde_json::to_string(&tree).unwrap();
        assert_eq!(Page::from_tree(serde_json::from_str(&kept).unwrap()), page);
    }

    #[test]
    fn a_header_still_repeats_nowhere_else() {
        // Another document keeps the first of a section written twice.
        let (tree, problems) = crate::from_text("preferences.md", "## look\n- variation: dark\n\n## look\n- variation: light\n").unwrap();
        assert_eq!(problems, ["[look]: twice; the first is kept"]);
        assert_eq!(tree["look"]["variation"], "dark");
        assert!(tree.get("look#2").is_none());
    }

    #[test]
    fn an_id_is_written_or_derived() {
        let page = Page::from_file("page.md", "## card\n- id: intro\n- text: A\n\n## card\n- text: B\n\n## card\n- id: card-2\n- text: C\n\n## card\n- text: D\n").unwrap();
        // The unnamed ones count among their own kind, and skip `card-2`, which is written.
        assert_eq!(shown(&page), [("intro", "card"), ("card-1", "card"), ("card-2", "card"), ("card-3", "card")]);
        assert!(page.has("intro") && !page.has("card"));
        // Written back, an `id` line only where reading would not give the id.
        let text = page.to_file("page.md").unwrap();
        assert_eq!(text.matches("- id:").count(), 1, "{text}");
        assert!(text.contains("- id: intro"), "{text}");
        assert_eq!(Page::from_file("page.md", &text).unwrap(), page);
    }

    #[test]
    fn an_id_that_shifts_what_others_derive_is_written_too() {
        // `card-1` is the second card's id, but reading would give it to the first.
        let page = Page { components: vec![card("card-2"), card("card-1")], notes: Vec::new() };
        let text = page.to_file("page.md").unwrap();
        assert_eq!(Page::from_file("page.md", &text).unwrap(), page, "{text}");
        // Derived ids as they are in order need no line.
        let plain = Page { components: vec![card("card-1"), card("card-2")], notes: Vec::new() };
        assert!(!plain.to_file("page.md").unwrap().contains("- id:"));
        // An id not made from its component is kept.
        let named = Page { components: vec![card("name")], notes: Vec::new() };
        assert!(named.to_file("page.md").unwrap().contains("- id: name"));
    }

    #[test]
    fn an_id_written_twice_is_noted_and_the_first_kept() {
        let page = Page::from_file("page.md", "## card\n- id: a\n- text: One\n\n## input\n- id: a\n\n## card\n- id: b-c\n").unwrap();
        assert_eq!(shown(&page), [("a", "card"), ("b-c", "card")]);
        assert_eq!(page.notes, ["[a]: twice; the first is kept"]);
        let odd = Page::from_file("page.md", "## card\n- id: a/b\n").unwrap();
        assert_eq!(shown(&odd), [("card-1", "card")]);
        assert!(odd.notes[0].contains("is not letters a-z, digits and dashes"), "{:?}", odd.notes);
    }

    #[test]
    fn the_older_form_reads_in_every_format_and_is_written_in_the_new() {
        let md = "## name\n- component: input\n- placeholder: Your name\n\n## intro\n- component: card\n- text: Hi\n\n## city\n- component: input\n- region: footer\n";
        let toml = "[name]\ncomponent = \"input\"\nplaceholder = \"Your name\"\n\n[intro]\ncomponent = \"card\"\ntext = \"Hi\"\n\n[city]\ncomponent = \"input\"\nregion = \"footer\"\n";
        let from_md = Page::from_file("page.md", md).unwrap();
        assert_eq!(from_md, Page::from_file("page.toml", toml).unwrap());
        assert_eq!(shown(&from_md), [("name", "input"), ("intro", "card"), ("city", "input")]);
        // A tree already in a database, in the older form, is the same page.
        let kept = json!({
            "name": { "component": "input", "placeholder": "Your name" },
            "intro": { "component": "card", "text": "Hi" },
            "city": { "component": "input", "region": "footer" },
        });
        assert_eq!(Page::from_tree(kept), from_md);
        // Written back, the new form, with the ids that are not derived.
        let text = from_md.to_file("page.md").unwrap();
        assert!(!text.contains("component") && text.contains("## input") && text.contains("## card"), "{text}");
        assert!(text.contains("- id: name") && text.contains("- id: intro") && text.contains("- id: city"), "{text}");
        assert_eq!(Page::from_file("page.md", &text).unwrap(), from_md);
    }

    #[test]
    fn an_unknown_header_is_a_component_the_app_is_told_it_lacks() {
        let page = Page::from_file("page.md", "## slider\n- value: 3\n").unwrap();
        assert_eq!(shown(&page), [("slider-1", "slider")]);
        assert!(page.notes.is_empty());
    }

    #[test]
    fn placing_an_id_again_changes_it_in_place() {
        let mut page = Page::default();
        assert!(!page.place(input("name", "Your name")));
        assert!(!page.place(input("city", "Your city")));
        assert!(page.place(input("name", "Full name")));
        assert_eq!(page.components, [input("name", "Full name"), input("city", "Your city")]);
    }

    #[test]
    fn a_component_sits_in_the_region_it_names() {
        let page = Page::from_file(
            "page.md",
            "## list\n- component: library\n- region: left\n\n## name\n- component: input\n\n## odd\n- component: tag\n- region: middle\n",
        )
        .unwrap();
        let placed: Vec<(&str, Region)> = page.components.iter().map(|placed| (placed.id.as_str(), placed.region)).collect();
        assert_eq!(placed, [("list", Region::Left), ("name", Region::Content)]);
        assert!(page.components[0].data.is_empty(), "the region is not data");
        assert_eq!(page.notes, ["[odd] middle: not a region (header, left, content, right, footer)"]);
        let starts: Vec<&str> = page.in_region(Region::Left).map(|placed| placed.id.as_str()).collect();
        assert_eq!(starts, ["list"]);
        // Content is where a component goes when it names none, so a file says it only for the others.
        let content_only = Page { components: vec![input("name", "")], notes: Vec::new() };
        assert!(!content_only.to_file("page.md").unwrap().contains("region"));
    }

    #[test]
    fn a_written_page_reads_back_the_same_in_both_formats() {
        let mut footer = input("city", "");
        footer.region = Region::Footer;
        let page = Page { components: vec![input("name", "Your name"), footer], notes: Vec::new() };
        for file_name in crate::format::file_names("page") {
            let text = page.to_file(&file_name).unwrap();
            assert_eq!(Page::from_file(&file_name, &text).unwrap(), page, "{file_name}");
        }
    }
}
