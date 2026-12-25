//! Runs before the core is compiled (Java: a Maven plugin that generates
//! sources). It reads the themes the app ships, in `themes/`, and checks
//! them strictly: they are ours, so a mistake in one must stop the build.
//!
//! - The default theme (`themes/default/theme.toml`) lists every token, so
//!   it becomes the token table the core compiles in. A token exists
//!   because the default theme lists it; no Rust file lists tokens by hand.
//! - Every other folder in `themes/` is a theme the app ships too. It sets
//!   only the tokens it changes; its file is compiled in as it is, and the
//!   core reads it at runtime as it reads any theme.
//! - A theme's pictures are files in its own folder, named by the file's
//!   name without the extension. The folder holds exactly the pictures the
//!   theme's values name: a file no value names, or a name with no file,
//!   stops the build. Each is compiled in, so it is there on every target,
//!   the browser included; the app decodes it. The default theme names
//!   none: it is every theme's fallback, and a picture is only looked up
//!   in the shown theme's own folder.
//!
//! It also reads the elements and the pages in `ui/`, checks them as
//! strictly, and writes them as the Rust the app draws (`skeleton`).

// The same theme file formats and value readers the core uses at runtime,
// compiled into this script too. The build only reads, so the writers go
// unused here.
#[allow(dead_code)]
#[path = "src/format/mod.rs"]
mod format;
#[allow(dead_code)]
#[path = "src/colour.rs"]
mod colour;
#[allow(dead_code)]
#[path = "src/setting.rs"]
mod setting;
#[path = "src/ui/outline.rs"]
mod outline;
// The app puts records in order and counts them: that part goes unused here.
#[allow(dead_code)]
#[path = "src/ui/check.rs"]
mod check;
// It checks the rows of a chart; what is drawn of them goes unused here.
#[allow(dead_code)]
#[path = "src/ui/chart.rs"]
mod chart;
// The days are counted by the app, each day.
#[allow(dead_code)]
#[path = "src/ui/days.rs"]
mod days;
#[path = "src/ui/layout.rs"]
mod layout;
#[path = "src/ui/panes.rs"]
mod panes;
// The build reads the keys file and checks its chords; who gets a key
// press is the app's to ask, so that part goes unused here.
#[allow(dead_code)]
#[path = "src/ui/keys.rs"]
mod keys;
// The same: how a prompt is written for the shell goes unused here.
#[allow(dead_code)]
#[path = "src/ui/prompt.rs"]
mod prompt;
#[path = "src/ui/reference.rs"]
mod reference;
// What a model's file holds, and the parameters in it. What a page asks of
// one goes unused here.
#[allow(dead_code)]
#[path = "src/models/file.rs"]
mod file;
#[allow(dead_code)]
#[path = "src/models/parameter.rs"]
mod parameter;

use setting::{MOST_PICTURE_BYTES, PictureName, Setting};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// The folder of shipped themes, from this crate's folder.
const THEMES: &str = "../../themes";

/// The folder of elements and pages, from this crate's folder.
const UI: &str = "../../ui";

/// The reference the build writes, from this crate's folder: every key and
/// value `ui/` takes. Written only when it changes.
const REFERENCE: &str = "../../docs/ui/reference.md";

/// What a theme folder may carry besides its theme file and pictures: its
/// frame, its elements' looks, its keys, and records it shows.
const THEME_PARTS: [&str; 4] = ["layout.md", "components.md", "keys.md", "data"];

/// The keys file, in `UI` and in a theme's folder.
const KEYS: &str = "keys.md";

/// The file of the prompt, in `UI`.
const PROMPT: &str = "prompt.md";

/// The file of the app's icons, in `UI`.
const ICONS: &str = "icons.md";

/// The default theme's folder and file, in `THEMES`.
const DEFAULT: &str = "default/theme.toml";

fn main() {
    let themes = Path::new(env!("CARGO_MANIFEST_DIR")).join(THEMES);
    // Build again whenever anything in `themes/` changes: a folder names a
    // directory, so cargo looks at every file in it, new ones included.
    println!("cargo::rerun-if-changed={}", themes.display());
    let default = read(&themes, &themes.join(DEFAULT));
    let values = defaults(&default).unwrap_or_else(|problems| stop(DEFAULT, &problems));
    no_pictures_in_default(&themes);
    let mut code = code(&default, &values);
    code.push_str(&shipped(&themes, &default, &values));

    let out = Path::new(&std::env::var("OUT_DIR").expect("cargo sets OUT_DIR")).join("defaults.rs");
    std::fs::write(out, code).expect("write the token table");

    // Each token, what it is for, and its value in the first variation.
    let about = default.sections.iter().find(|s| s.name == "about").expect("defaults checked [about]");
    let first = default.sections.iter().find(|s| s.name != "about").expect("defaults checked a variation");
    let tokens: Vec<reference::Token> = about
        .pairs
        .iter()
        .map(|pair| {
            let value = first.pairs.iter().find(|set| set.key == pair.key).map(|set| set.value.clone()).unwrap_or_default();
            (pair.key.clone(), pair.value.clone(), value)
        })
        .collect();
    skeleton(&themes, &tokens);
    pets(Path::new(env!("CARGO_MANIFEST_DIR")));
    models(Path::new(env!("CARGO_MANIFEST_DIR")));
}

/// The models the app knows of from the start, as Rust: each folder's name
/// in `models/`, and the text of its `model.md`. Each is read here: a file
/// with no hash, or from a place that is not safe, stops the build. (What
/// has an `## endpoint` a test reads, as the core's own reader is not here.)
fn models(core: &Path) {
    let models = core.join("../../models");
    println!("cargo::rerun-if-changed={}", models.display());
    let models = models.canonicalize().expect("find models/");
    let mut out = String::from("&[\n");
    let mut problems = Vec::new();
    let of_a_server = std::fs::read_to_string(models.join("server.md")).expect("read models/server.md");
    problems.extend(file::Model::read_parameters("server.md", &of_a_server).err().into_iter().flatten().map(|problem| format!("models/{problem}")));
    for name in folders_in(&models).into_iter().filter(|name| models.join(name).is_dir()) {
        let file = models.join(&name).join("model.md");
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        if !text.lines().any(|line| line.trim_end() == "## endpoint") {
            problems.extend(file::Model::read(&name, &text).err().into_iter().flatten().map(|problem| format!("models/{problem}")));
        }
        writeln!(out, "    ({name:?}, include_str!({:?})),", file.display().to_string()).unwrap();
    }
    if !problems.is_empty() {
        panic!("{}", problems.join("\n"));
    }
    out.push_str("]\n");
    let file = Path::new(&std::env::var("OUT_DIR").expect("cargo sets OUT_DIR")).join("models.rs");
    std::fs::write(file, out).expect("write the models");
}

/// The pets the app ships, as Rust: each folder's name in `pets/`, and the
/// text of its `pet.md`. A test reads each one.
fn pets(core: &Path) {
    let pets = core.join("../../pets");
    println!("cargo::rerun-if-changed={}", pets.display());
    let pets = pets.canonicalize().expect("find pets/");
    let mut out = String::from("&[\n");
    for name in folders_in(&pets) {
        let file = pets.join(&name).join("pet.md");
        writeln!(out, "    ({name:?}, include_str!({:?})),", file.display().to_string()).unwrap();
    }
    out.push_str("]\n");
    let file = Path::new(&std::env::var("OUT_DIR").expect("cargo sets OUT_DIR")).join("pets.rs");
    std::fs::write(file, out).expect("write the pets");
}

/// The elements and the pages, from `ui/`, as Rust. A mistake in any
/// file there stops the build, listing every one.
fn skeleton(themes: &Path, tokens: &[reference::Token]) {
    let ui = Path::new(env!("CARGO_MANIFEST_DIR")).join(UI);
    println!("cargo::rerun-if-changed={}", ui.display());
    let mut problems = Vec::new();
    let files = files(&ui, &mut problems);
    let languages = languages(&ui);
    let mut read = check::Ui { words: languages[0].for_files(), ..Default::default() };
    problems.extend(read.add("ui/", &files));
    // The pinned pages always exist, and the gallery is what the check draws.
    for needed in check::PINNED.into_iter().chain(["gallery"]) {
        if problems.is_empty() && !read.pages.iter().any(|page| page.name == needed) {
            problems.push(format!("ui/pages/{needed}.md: missing"));
        }
    }
    if let Some(gallery) = read.pages.iter().find(|page| page.name == "gallery") {
        problems.extend(check::not_shown("ui/pages/gallery.md", &gallery.placed, &read.contracts));
    }
    // The lists the frame draws from a component: each has its component
    // and its object, and the two fit.
    if problems.is_empty() {
        for (shows, _, _) in check::FRAME_LISTS {
            problems.extend(check::frame_list(shows, &read).err().into_iter().flatten());
        }
        // And those the workspace's panes draw: the same check.
        for (component, object) in check::PANE_LISTS {
            problems.extend(check::listed("panes", component, object, &read).err().into_iter().flatten());
        }
    }
    if !problems.is_empty() {
        panic!("{}", problems.join("\n"));
    }
    let frame = std::fs::read_to_string(ui.join("layout.md")).map_err(|e| vec![format!("ui/layout.md: cannot read it: {e}")]);
    let frame = frame.and_then(|text| layout::layout("ui/layout.md", &text)).unwrap_or_else(|problems| panic!("{}", problems.join("\n")));
    let panes = std::fs::read_to_string(ui.join("panes.md")).map_err(|e| vec![format!("ui/panes.md: cannot read it: {e}")]);
    let panes = panes.and_then(|text| panes::panes("ui/panes.md", &text)).unwrap_or_else(|problems| panic!("{}", problems.join("\n")));
    // The keys the app ships: every chord read, none bound twice. Whether
    // each tool is one the app has, the app's own tests say (`keys.rs`).
    let keys_file = ui.join(KEYS);
    let stock = std::fs::read_to_string(&keys_file).map_err(|e| vec![format!("ui/{KEYS}: cannot read it: {e}")]);
    let stock = stock.and_then(|text| keys::read(&format!("ui/{KEYS}"), &text)).unwrap_or_else(|problems| panic!("{}", problems.join("\n")));
    let mut code = check::code(&read.contracts);
    code.push_str(&carried(&ui, &files));
    let keys_file = keys_file.canonicalize().unwrap_or(keys_file);
    writeln!(code, "/// The keys the app ships (`ui/keys.md`), as written. The build checked it.\npub const KEYS: &str = include_str!({:?});\n", keys_file.display().to_string()).unwrap();
    // The prompt of the Linux machine's shell: every part one there is.
    let prompt_file = ui.join(PROMPT);
    let prompt = std::fs::read_to_string(&prompt_file).map_err(|e| vec![format!("ui/{PROMPT}: cannot read it: {e}")]);
    let prompt = prompt.and_then(|text| prompt::read(&format!("ui/{PROMPT}"), &text)).unwrap_or_else(|problems| panic!("{}", problems.join("\n")));
    let prompt_file = prompt_file.canonicalize().unwrap_or(prompt_file);
    writeln!(code, "/// The prompt the app ships (`ui/prompt.md`), as written. The build checked it.\npub const PROMPT: &str = include_str!({:?});\n", prompt_file.display().to_string()).unwrap();
    let icons = icons(&ui);
    let rows: String = icons.iter().map(|(name, picture)| format!("    ({name:?}, {picture:?}),\n")).collect();
    let named: String = icons.iter().map(|(name, picture)| format!("    pub const {}: super::Icon = super::Icon({picture:?});\n", name.to_uppercase().replace('-', "_"))).collect();
    writeln!(code, "/// Every sign of the app and its picture (`ui/icons.md`).\npub const ICONS: &[(&str, &str)] = &[\n{rows}];\n\npub mod icon {{\n{named}}}\n").unwrap();
    code.push_str(&check::words_code(&languages));
    code.push_str(&layout::code(&frame));
    code.push_str(&panes::code(&panes));
    code.push_str(&theme_parts(themes, &frame, &read));
    let gallery = files.iter().find(|file| file.folder == "pages" && file.name == "gallery").map(|file| file.text.as_str()).unwrap_or_default();
    let parts = reference::Parts { tokens, areas: &frame, panes: &panes, keys: &stock, prompt: &prompt, icons: &icons, ui: &read, languages: &languages, gallery };
    write_if_changed(&Path::new(env!("CARGO_MANIFEST_DIR")).join(REFERENCE), &reference::reference(&parts));
    let out = Path::new(&std::env::var("OUT_DIR").expect("cargo sets OUT_DIR")).join("ui.rs");
    std::fs::write(out, code).expect("write the skeleton");
}

/// Each sign of the app and its picture's name, from `ui/icons.md`.
fn icons(ui: &Path) -> Vec<(String, String)> {
    let outline = outline::read(&std::fs::read_to_string(ui.join(ICONS)).expect("read ui/icons.md"));
    let mut problems: Vec<String> = outline.problems.iter().map(|(number, problem)| format!("ui/{ICONS}, line {number}: {problem}")).collect();
    let mut icons = Vec::new();
    for line in outline.sections.iter().flat_map(|section| &section.lines) {
        match &line.value {
            Some(picture) if is_token_name(&line.key) && is_token_name(picture) && line.inside.is_empty() && !icons.iter().any(|(name, _)| *name == line.key) => icons.push((line.key.clone(), picture.clone())),
            _ => problems.push(format!("ui/{ICONS}, line {}: write each sign once, as `- done: check`", line.number)),
        }
    }
    if !problems.is_empty() {
        panic!("{}", problems.join("\n"));
    }
    icons
}

/// The language the app speaks until another is picked, and every other is checked against.
const FIRST_LANGUAGE: &str = "en";

/// The words of the app and of its pages, a language a file in `ui/words/`, the first language
/// first. Each other one says all that it says.
fn languages(ui: &Path) -> Vec<check::Language> {
    let mut problems = Vec::new();
    let mut languages = Vec::new();
    for (file, code, text) in markdown(ui, "words", &mut problems) {
        let (language, found) = check::language(&file, &code, &text);
        problems.extend(found);
        if language.name.is_empty() {
            problems.push(format!("{file}, line 1: say the language's own name first: `English`"));
        }
        languages.push(language);
    }
    languages.sort_by_key(|language| language.code != FIRST_LANGUAGE);
    match languages.split_first() {
        Some((first, others)) if first.code == FIRST_LANGUAGE => problems.extend(others.iter().flat_map(|other| check::untranslated(first, other))),
        _ => problems.push(format!("ui/words/{FIRST_LANGUAGE}.md: missing, or not read")),
    }
    if !problems.is_empty() {
        panic!("{}", problems.join("\n"));
    }
    languages
}

/// Every file of `ui/` but its frame and its words: each folder's, then each object's
/// records, in `ui/data/<object>/`.
fn files(ui: &Path, problems: &mut Vec<String>) -> Vec<check::File> {
    let mut folders: Vec<String> = ["elements", "objects", "components", "pages"].map(String::from).to_vec();
    folders.extend(folders_in(&ui.join("data")).into_iter().map(|object| format!("data/{object}")));
    let read = |folder: String| markdown(ui, &folder, problems).into_iter().map(move |(_, name, text)| check::File { folder: folder.clone(), name, text }).collect::<Vec<_>>();
    let mut files: Vec<check::File> = folders.into_iter().flat_map(read).collect();
    pages_under(ui, "", &mut files, problems);
    files
}

/// The pages in the folders of `ui/pages/<within>`, however deep: a page's
/// name is where its file is, `settings/general`.
fn pages_under(ui: &Path, within: &str, files: &mut Vec<check::File>, problems: &mut Vec<String>) {
    let pages = Path::new("pages").join(within);
    for folder in folders_in(&ui.join(&pages)).into_iter().filter(|name| ui.join(&pages).join(name).is_dir()) {
        let at = if within.is_empty() { folder } else { format!("{within}/{folder}") };
        for (_, name, text) in markdown(ui, &format!("pages/{at}"), problems) {
            files.push(check::File { folder: "pages".into(), name: format!("{at}/{name}"), text });
        }
        pages_under(ui, &at, files, problems);
    }
}

/// The folders in `path`, in name order; none when it is not there.
fn folders_in(path: &Path) -> Vec<String> {
    let entries = std::fs::read_dir(path).into_iter().flatten().flatten();
    let mut names: Vec<String> = entries.map(|entry| entry.file_name().to_string_lossy().into_owned()).filter(|name| !name.starts_with('.')).collect();
    names.sort();
    names
}

/// The files of `ui/` the app reads when it starts, as Rust: each by its
/// folder and name, its text carried into the app. The build checked them.
fn carried(ui: &Path, files: &[check::File]) -> String {
    let mut out = String::from("/// The files of `ui/` the app reads: folder, name, text.\npub(crate) const UI_FILES: &[(&str, &str, &str)] = &[\n");
    for file in files {
        let path = ui.join(&file.folder).join(format!("{}.md", file.name));
        let path = path.canonicalize().unwrap_or(path);
        writeln!(out, "    ({:?}, {:?}, include_str!({:?})),", file.folder, file.name, path.display().to_string()).unwrap();
    }
    out.push_str("];\n\n");
    out
}

/// What each shipped theme's folder carries besides tokens and pictures,
/// as Rust (`THEME_PARTS`): its frame (`layout.md`, over `frame`), its
/// elements' looks and measures (`components.md`), its keys (`keys.md`, read over the
/// app's own), and the records it shows
/// (`data/<place>/`). Each is optional, and checked as `ui/` is. Keyed by
/// the theme's name, as the app knows a theme.
fn theme_parts(themes: &Path, frame: &[layout::Area], ui: &check::Ui) -> String {
    let mut folders: Vec<PathBuf> = std::fs::read_dir(themes)
        .expect("read themes/")
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir() && !path.ends_with("default"))
        .collect();
    folders.sort();
    let mut problems = Vec::new();
    let mut out = String::from("\n/// What each shipped theme carries besides its tokens, by the theme's name\n/// (`themes/<folder>/layout.md`, `components.md`, `keys.md`, `data/`). The build checked each.\npub const THEME_PARTS: &[ThemeParts] = &[\n");
    for folder in folders {
        let name = folder.file_name().and_then(|name| name.to_str()).unwrap_or_default().to_string();
        let files: Vec<PathBuf> = format::file_names("theme").map(|file| folder.join(file)).filter(|path| path.is_file()).collect();
        let Some(theme) = files.first().map(|path| read(themes, path)) else { continue };
        let theme_name = theme.name.clone().unwrap_or_default();
        let text = |file: &str| std::fs::read_to_string(folder.join(file)).ok();
        let layout = match text("layout.md") {
            None => "None".to_string(),
            Some(text) => match layout::over(&format!("themes/{name}/layout.md"), &text, frame) {
                Ok(areas) => format!("Some({})", layout::expression(&areas)),
                Err(found) => {
                    problems.extend(found);
                    "None".to_string()
                }
            },
        };
        let looks = match text("components.md") {
            None => Vec::new(),
            Some(text) => check::looks(&format!("themes/{name}/components.md"), &text, &ui.contracts).unwrap_or_else(|found| {
                problems.extend(found);
                Vec::new()
            }),
        };
        let measures = match text("components.md") {
            None => Vec::new(),
            Some(text) => check::measures(&format!("themes/{name}/components.md"), &text, &ui.contracts).unwrap_or_else(|found| {
                problems.extend(found);
                Vec::new()
            }),
        };
        // Its keys, carried as written: the app reads them over its own.
        let keys = match text(KEYS) {
            None => "None".to_string(),
            Some(text) => match keys::read(&format!("themes/{name}/{KEYS}"), &text) {
                Ok(_) => format!("Some(include_str!({:?}))", folder.join(KEYS).display().to_string()),
                Err(found) => {
                    problems.extend(found);
                    "None".to_string()
                }
            },
        };
        let mut records = String::new();
        let data = folder.join("data");
        for place in folders_in(&data) {
            let mut shipped = Vec::new();
            for (file, id, text) in markdown(&data, &place, &mut problems) {
                let file = format!("themes/{name}/data/{}", file.trim_start_matches("ui/"));
                match check::record(&file, &id, &text) {
                    Ok(values) => shipped.push((id, values)),
                    Err(found) => problems.extend(found),
                }
            }
            for one in &shipped {
                problems.extend(check::record_problems(&format!("themes/{name}/data/{place}"), &place, one, &ui.objects));
            }
            let rows: Vec<String> = shipped
                .iter()
                .map(|(id, values)| {
                    let values: Vec<String> = values.iter().map(|(key, words)| format!("({key:?}, {words:?})")).collect();
                    format!("({id:?}, &[{}])", values.join(", "))
                })
                .collect();
            write!(records, "({place:?}, &[{}]), ", rows.join(", ")).unwrap();
        }
        let looks: Vec<String> = looks.iter().map(|(element, look)| format!("({element:?}, {look:?})")).collect();
        writeln!(out, "    ThemeParts {{\n        theme: {theme_name:?},\n        layout: {layout},\n        looks: &[{}],\n        measures: &{measures:?},\n        keys: {keys},\n        records: &[{records}],\n    }},", looks.join(", ")).unwrap();
    }
    if !problems.is_empty() {
        panic!("{}", problems.join("\n"));
    }
    out.push_str("];\n");
    out
}

/// Write `text` to `path` unless it holds it already, so a build that
/// changes nothing touches nothing.
fn write_if_changed(path: &Path, text: &str) {
    if std::fs::read_to_string(path).is_ok_and(|old| old == text) {
        return;
    }
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).expect("make the reference's folder");
    }
    std::fs::write(path, text).expect("write the reference");
}

/// Every Markdown file in `ui/<folder>`, in name order: its path as the
/// build shows it, its name without the extension, and its text.
fn markdown(ui: &Path, folder: &str, problems: &mut Vec<String>) -> Vec<(String, String, String)> {
    let mut paths: Vec<PathBuf> = match std::fs::read_dir(ui.join(folder)) {
        Ok(entries) => entries.flatten().map(|entry| entry.path()).collect(),
        Err(e) => {
            problems.push(format!("ui/{folder}: cannot read it: {e}"));
            Vec::new()
        }
    };
    paths.sort();
    let mut files = Vec::new();
    for path in paths {
        let file_name = path.file_name().and_then(|name| name.to_str()).unwrap_or_default().to_string();
        // Finder writes a .DS_Store into any folder it opens.
        if file_name.starts_with('.') {
            continue;
        }
        // Pages sit in folders, read by `pages_under`.
        if folder.starts_with("pages") && path.is_dir() {
            continue;
        }
        let file = format!("ui/{folder}/{file_name}");
        let Some(name) = file_name.strip_suffix(".md") else {
            problems.push(format!("{file}: only Markdown (.md) files go here"));
            continue;
        };
        match std::fs::read_to_string(&path) {
            Ok(text) => files.push((file, name.to_string(), text)),
            Err(e) => problems.push(format!("{file}: cannot read it: {e}")),
        }
    }
    files
}

/// The default theme's folder holds its theme file and nothing else: it is
/// every theme's fallback, so it has no picture to give.
fn no_pictures_in_default(themes: &Path) {
    let folder = Path::new(DEFAULT).parent().unwrap_or(Path::new(""));
    let strays: Vec<String> = std::fs::read_dir(themes.join(folder))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|file| !file.starts_with('.') && !file.starts_with("theme."))
        .map(|file| format!("themes/{}/{file}: the default theme has no pictures", folder.display()))
        .collect();
    if !strays.is_empty() {
        panic!("{}", strays.join("\n"));
    }
}

/// Stop the build, naming the file and every problem in it.
fn stop(file: &str, problems: &[String]) -> ! {
    panic!("themes/{file}:\n  {}", problems.join("\n  "));
}

/// The file at `path` (in `themes`), read in the format its name gives.
fn read(themes: &Path, path: &Path) -> format::File {
    let shown = shown(themes, path);
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| stop(&shown, &[format!("cannot read it: {e}")]));
    let file_name = path.file_name().and_then(|name| name.to_str()).unwrap_or_default();
    let format = format::for_file(file_name).unwrap_or_else(|e| stop(&shown, &[e]));
    format.read(&text)
}

/// A path as the build shows it: from `themes/`.
fn shown(themes: &Path, path: &Path) -> String {
    path.strip_prefix(themes).unwrap_or(path).display().to_string()
}

/// Check the default theme: every token's value in every variation,
/// `values[token][variation]`, or a list of what is wrong.
///
/// The rules: a `name`; an `[about]` section whose names are the tokens;
/// every other section is a variation that gives every token a value, and
/// nothing else. The first variation's value fixes a token's kind (a
/// colour, a size, …); every other variation gives the same kind.
fn defaults(file: &format::File) -> Result<Vec<Vec<Setting>>, Vec<String>> {
    // Whatever the reader could not make sense of stops the build first.
    let mut problems = file.problems.clone();
    if file.name.is_none() {
        problems.push("no `name = \"...\"` line".to_string());
    }
    let Some(about) = file.sections.iter().find(|s| s.name == "about") else {
        problems.push("no [about] section: it lists every token".to_string());
        return Err(problems);
    };
    for pair in &about.pairs {
        if !is_token_name(&pair.key) {
            problems.push(format!("[about] {}: a token name is lower-case letters, digits and dashes", pair.key));
        }
    }
    let variations: Vec<&format::Section> = file.sections.iter().filter(|s| s.name != "about").collect();
    let Some(first) = variations.first() else {
        problems.push("no variation: add [light] and [dark]".to_string());
        return Err(problems);
    };

    // Each token's kind, from the first variation. The other variations are
    // read as these kinds, so until every kind is known they cannot be
    // checked: a problem here stops the check.
    let mut kinds = Vec::new();
    for token in &about.pairs {
        match first.pairs.iter().find(|pair| pair.key == token.key) {
            Some(pair) => match Setting::read_default(&pair.value) {
                Ok(kind) => kinds.push(kind),
                Err(problem) => problems.push(format!("[{}] {} = \"{}\": {problem}", first.name, pair.key, pair.value)),
            },
            None => problems.push(missing(&first.name, &token.key)),
        }
    }
    if !problems.is_empty() {
        return Err(problems);
    }

    // values[token][variation], in the order of [about] and of the sections.
    let mut values = vec![Vec::new(); about.pairs.len()];
    for variation in &variations {
        let set = check_values(variation, about, &kinds, false, &mut problems);
        for (t, token) in about.pairs.iter().map(|pair| &pair.key).enumerate() {
            match set.iter().find(|(key, _)| key == token) {
                Some((_, setting)) => values[t].push(*setting),
                // A value that did not read is noted already; only one left
                // out is missing.
                None if !variation.pairs.iter().any(|pair| &pair.key == token) => problems.push(missing(&variation.name, token)),
                None => {}
            }
        }
    }

    // The default is every theme's fallback, and a theme's picture is a file
    // in its own folder: a picture named here would have no folder.
    for (token, row) in about.pairs.iter().zip(&values) {
        for (variation, setting) in variations.iter().zip(row) {
            if matches!(setting, Setting::Picture(Some(_))) {
                problems.push(format!("[{}] {}: the default theme names no picture (it has no folder of its own)", variation.name, token.key));
            }
        }
    }
    if !problems.is_empty() {
        return Err(problems);
    }
    Ok(values)
}

/// The problem of a token the default theme leaves out of a variation.
fn missing(variation: &str, token: &str) -> String {
    format!("[{variation}] {token}: missing; every token needs a value in every variation")
}

/// The one check of a variation's values, for every theme the app ships:
/// each key is a token (`about` lists them) and each value is of that
/// token's kind (`kinds`, in `about`'s order). Gives the values that pass,
/// by token name, and adds a problem for each that does not.
fn check_values(
    variation: &format::Section,
    about: &format::Section,
    kinds: &[Setting],
    own: bool,
    problems: &mut Vec<String>,
) -> Vec<(String, Setting)> {
    let mut set = Vec::new();
    // A variation of a theme's own gives `from` besides its tokens.
    for pair in variation.pairs.iter().filter(|pair| !(own && pair.key == "from")) {
        let Some(t) = about.pairs.iter().position(|token| token.key == pair.key) else {
            problems.push(format!("[{}] {}: not a token; list it in the default theme's [about] first", variation.name, pair.key));
            continue;
        };
        match kinds[t].read_like(&pair.value) {
            Ok(setting) => set.push((pair.key.clone(), setting)),
            Err(problem) => problems.push(format!("[{}] {} = \"{}\": {problem}", variation.name, pair.key, pair.value)),
        }
    }
    set
}

/// A variation a shipped theme adds besides the base ones (`variations`):
/// a name of lower-case letters, digits and dashes, and `from`, the base
/// variation it starts from.
fn own_variation(section: &format::Section, variations: &[&str], problems: &mut Vec<String>) {
    let name = &section.name;
    let plain = !name.is_empty()
        && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !name.starts_with('-')
        && !name.ends_with('-')
        && !name.contains("--");
    if !plain || name == "about" {
        problems.push(format!("[{name}]: not a variation's name (lower-case letters, digits and dashes)"));
    }
    match section.pairs.iter().find(|pair| pair.key == "from") {
        Some(from) if variations.contains(&from.value.as_str()) => {}
        Some(from) => problems.push(format!("[{name}] from = \"{}\": not a base variation ({})", from.value, variations.join(", "))),
        None => problems.push(format!("[{name}]: not a base variation ({0}); a variation of its own says which it starts from: `from: {1}`", variations.join(", "), variations[0])),
    }
}

/// Every other theme in `themes/`, one folder each, in folder order: each
/// checked as strictly as the default (but it sets only what it changes),
/// then compiled in as its file's name and text, and the pictures in its
/// folder. `values` are the default theme's, which give each token's kind.
fn shipped(themes: &Path, default: &format::File, values: &[Vec<Setting>]) -> String {
    let about = default.sections.iter().find(|s| s.name == "about").expect("defaults checked [about]");
    let variations: Vec<&str> = default.sections.iter().map(|s| s.name.as_str()).filter(|&name| name != "about").collect();
    // Every variation of a token holds one kind, so the first gives it.
    let kinds: Vec<Setting> = values.iter().map(|token| token[0]).collect();

    let mut folders: Vec<PathBuf> = std::fs::read_dir(themes)
        .expect("read themes/")
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir() && !path.ends_with("default"))
        .collect();
    folders.sort();

    let mut out = String::from(
        "\n/// The themes the app ships besides the default, from `themes/`, in folder\n\
         /// order: each file's name and text as it is, and its folder's pictures.\n\
         /// The build checked each.\n\
         pub const SHIPPED: &[Shipped] = &[\n",
    );
    for folder in folders {
        // One theme file: `theme` in a format the app reads.
        let files: Vec<PathBuf> = format::file_names("theme").map(|name| folder.join(name)).filter(|path| path.is_file()).collect();
        let [path] = files.as_slice() else {
            stop(&shown(themes, &folder), &["one theme file: theme.toml or theme.md".to_string()]);
        };
        let file = read(themes, path);
        let mut problems = file.problems.clone();
        if file.name.is_none() {
            problems.push("no name".to_string());
        }
        // The pictures the theme's values name, from every variation.
        let mut named: Vec<PictureName> = Vec::new();
        for section in &file.sections {
            // A variation of the theme's own: it names the base one it
            // starts from, and its other keys are tokens like any variation's.
            let own = !variations.contains(&section.name.as_str());
            if own {
                own_variation(section, &variations, &mut problems);
            }
            for (_, setting) in check_values(section, about, &kinds, own, &mut problems) {
                if let Setting::Picture(Some(name)) = setting {
                    named.push(name);
                }
            }
        }
        if !problems.is_empty() {
            stop(&shown(themes, path), &problems);
        }
        named.sort_by(|a, b| a.as_str().cmp(b.as_str()));
        named.dedup();
        let pictures = pictures(themes, &folder, &named);

        let file_name = path.file_name().and_then(|name| name.to_str()).unwrap_or_default();
        writeln!(
            out,
            "    Shipped {{\n        name: {:?},\n        file_name: {file_name:?},\n        text: include_str!({:?}),\n        pictures: &[",
            file.name.as_deref().unwrap_or_default(),
            path.display().to_string()
        )
        .unwrap();
        for (file, path) in &pictures {
            writeln!(out, "            ({file:?}, include_bytes!({:?})),", path.display().to_string()).unwrap();
        }
        out.push_str("        ],\n    },\n");
    }
    out.push_str("];\n");
    out
}

/// Every picture in a theme's `folder`, as its file name and path, in file
/// name order. Each is checked: a `.jpg`, `.jpeg` or `.png` with a picture's
/// name, at most `MOST_PICTURE_BYTES`, one file per name, and a file that
/// one of the theme's values (`named`) names. Every name a value gives has a
/// file. A mistake stops the build, listing every problem, each naming its
/// file from `themes/`. Hidden files are not pictures, and not mistakes
/// either: Finder writes a .DS_Store into any folder it opens. Nor is the
/// theme file.
fn pictures(themes: &Path, folder: &Path, named: &[PictureName]) -> Vec<(String, PathBuf)> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(folder)
        .unwrap_or_else(|e| stop(&shown(themes, folder), &[format!("cannot read it: {e}")]))
        .flatten()
        .map(|entry| entry.path())
        .collect();
    paths.sort();

    let mut found: Vec<(String, PathBuf)> = Vec::new();
    let mut names: Vec<PictureName> = Vec::new();
    let mut problems = Vec::new();
    for path in paths {
        let file = path.file_name().and_then(|name| name.to_str()).unwrap_or_default().to_string();
        // The theme file, and what else a theme folder carries (`theme_parts`).
        if file.starts_with('.') || file.starts_with("theme.") || THEME_PARTS.contains(&file.as_str()) {
            continue;
        }
        let at = format!("themes/{}", shown(themes, &path));
        let name = match PictureName::from_file(&file) {
            Ok(name) => name,
            Err(problem) => {
                problems.push(format!("themes/{}/{problem}", shown(themes, folder)));
                continue;
            }
        };
        let bytes = std::fs::metadata(&path).map(|metadata| metadata.len()).unwrap_or_default();
        if bytes > MOST_PICTURE_BYTES {
            problems.push(format!("{at}: {bytes} bytes; a picture is at most 1 MB"));
            continue;
        }
        if names.contains(&name) {
            problems.push(format!("{at}: a second picture named {name}"));
            continue;
        }
        if !named.contains(&name) {
            problems.push(format!("{at}: no value of the theme names it"));
            continue;
        }
        names.push(name);
        found.push((file, path));
    }
    for name in named {
        if !names.contains(name) {
            problems.push(format!("themes/{}: a value names {name}, but the folder has no picture of that name", shown(themes, folder)));
        }
    }
    if !problems.is_empty() {
        panic!("{}", problems.join("\n"));
    }
    found
}

/// Lower-case letters, digits and dashes, starting with a letter: it also
/// becomes a Rust constant name (`color-accent` → `COLOR_ACCENT`).
fn is_token_name(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_lowercase())
        && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// The Rust the core compiles in, from the default theme `file` and its
/// `values` (both checked by `defaults`). `{:?}` writes a string as a Rust
/// literal.
fn code(file: &format::File, values: &[Vec<Setting>]) -> String {
    let name = file.name.as_deref().unwrap_or_default();
    let about = file.sections.iter().find(|s| s.name == "about").expect("defaults checked [about]");
    let variations: Vec<&str> = file.sections.iter().map(|s| s.name.as_str()).filter(|&name| name != "about").collect();

    let mut out = String::from("// Written by crates/core/build.rs from the themes in themes/.\n// Edit those files, not this one.\n\n");

    writeln!(out, "/// The default theme's name.\npub const DEFAULT_NAME: &str = {name:?};\n").unwrap();

    writeln!(out, "/// The variations every theme has, in the default theme's order.\npub const VARIATIONS: &[&str] = &{variations:?};\n").unwrap();

    out.push_str("/// Every token this app supports, in the default theme's order.\npub const TOKENS: &[Token] = &[\n");
    for (pair, defaults) in about.pairs.iter().zip(values) {
        let defaults: Vec<String> = defaults.iter().map(|&setting| setting_code(setting)).collect();
        writeln!(out, "    Token {{ name: {:?}, about: {:?}, defaults: &[{}] }},", pair.key, pair.value, defaults.join(", ")).unwrap();
    }
    out.push_str("];\n\n");

    // Each id has its kind's type, so code that asks the look for a size
    // with a colour token does not compile. Full paths: a kind no token has
    // yet would leave an imported name unused.
    out.push_str("/// Each token's place in `TOKENS`, typed by its kind, for code that draws with one.\npub mod id {\n");
    for (t, (pair, defaults)) in about.pairs.iter().zip(values).enumerate() {
        let kind = match defaults[0] {
            Setting::Colour(_) => "ColourToken",
            Setting::Size(_) => "SizeToken",
            Setting::Scale(_) => "ScaleToken",
            Setting::Weight(_) => "WeightToken",
            Setting::Font(_) => "FontToken",
            Setting::Picture(_) => "PictureToken",
        };
        let constant = pair.key.to_uppercase().replace('-', "_");
        writeln!(out, "    pub const {constant}: super::{kind} = super::{kind}(super::TokenId({t}));").unwrap();
    }
    out.push_str("}\n");
    out
}

/// One setting as the Rust that makes it. `{:?}` writes an `f32` with its
/// point (`12.0`), so it stays a float, and a name as `Some("…")`.
fn setting_code(setting: Setting) -> String {
    match setting {
        Setting::Colour(rgba) => format!("Setting::Colour(Rgba(0x{:08X}))", rgba.0),
        Setting::Size(number) => format!("Setting::Size({number:?})"),
        Setting::Scale(times) => format!("Setting::Scale({times:?})"),
        Setting::Weight(weight) => format!("Setting::Weight({weight})"),
        Setting::Font(None) => "Setting::Font(None)".to_string(),
        Setting::Font(Some(name)) => format!("Setting::Font(Some(FontName::shipped({:?})))", name.as_str()),
        Setting::Picture(name) => format!("Setting::Picture({name:?})"),
    }
}
