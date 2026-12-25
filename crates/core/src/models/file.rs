//! A model's file, `models/{name}/model.md`: who does the work for a role, and all a page or a tool has
//! to know of it. The shipped ones are read by the build, which stops at any mistake; a person's own when
//! it is saved and each time it is used.
//!
//! ```markdown
//! Reads aloud, in English and Spanish.
//!
//! ## model
//! - name: Kokoro
//! - role: speak
//! - runs: here
//! - shape: kokoro
//! ...
//! ## parameter      what can be set (parameter.rs), once for each
//! ## file           what is fetched, once for each
//! - part: voice-maker
//! - path: kokoro.onnx
//! - size: 340639505
//! - sha256: 763aa6...
//! ```
//!
//! | `runs:`   | who does the work                     | has |
//! |-----------|---------------------------------------|-----|
//! | `system`  | this device's own, or the browser's   | nothing else |
//! | `here`    | this app, with files it fetched       | `shape`, `licence`, `from`, files |
//! | `server`  | a program at an address               | `api`, `address`, `model`, and `key` when it needs one |
//! | `plug`    | a program of the person's own, which the app starts (docs/plugs.md) | `program`: its line |
//!
//! What thinks, a server or a program on this computer, has a file of another form (`engine/endpoint.rs`),
//! whoever wrote it; what can be set of any server that does is in `models/server.md` (`read_parameters`).
//!
//! (The build compiles this file too, so it names nothing else of the core.)

use super::outline::{self, Line, Section};
use super::parameter::{Kind, Only, Parameter};

/// What is done for the person.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Role {
    Listen,
    Speak,
    Think,
}

/// Every role, in the order a page shows them.
pub const ROLES: [Role; 3] = [Role::Listen, Role::Speak, Role::Think];

impl Role {
    pub fn name(self) -> &'static str {
        match self {
            Role::Listen => "listen",
            Role::Speak => "speak",
            Role::Think => "think",
        }
    }

    pub fn named(name: &str) -> Option<Role> {
        ROLES.into_iter().find(|role| role.name() == name)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Runs {
    System,
    Here,
    Server,
    Command,
    Plug,
}

const RUNS: [(&str, Runs); 5] = [("system", Runs::System), ("here", Runs::Here), ("server", Runs::Server), ("command", Runs::Command), ("plug", Runs::Plug)];

/// One file of a model that runs here.
#[derive(Clone, Debug, PartialEq)]
pub struct File {
    /// What it is to the shape: `encoder`, `voice`.
    pub part: String,
    /// A voice's name, and the language it is for.
    pub name: String,
    pub language: String,
    pub licence: String,
    /// Its whole address.
    pub address: String,
    pub size: u64,
    /// 64 letters a-f and digits.
    pub sha256: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    /// Its folder's name: what the preferences point at.
    pub id: String,
    /// What a person calls it.
    pub name: String,
    pub about: String,
    pub roles: Vec<Role>,
    pub runs: Runs,
    /// Which piece of our code runs its files (`SHAPES`).
    pub shape: String,
    /// The tongues it knows (`en`); none: it does not say.
    pub languages: Vec<String>,
    pub licence: String,
    /// The most memory it takes, in MB; 0: it does not say.
    pub memory: u32,
    pub parameters: Vec<Parameter>,
    pub files: Vec<File>,
    /// The line that runs a plug: the program, then its arguments.
    pub program: String,
    /// A server's way to be asked, its address, the model's name there, and the name of the environment
    /// variable that holds its key.
    pub api: String,
    pub address: String,
    pub model: String,
    pub key_from: String,
    /// Why it is not run inside a page of a browser, as it was measured there (a sentence, or the key of one in the
    /// app's words); empty: it was never tried.
    pub not_in_a_page: String,
}

/// A kind of calculation this app has code for: its role, the parts it needs, and the parameters it knows.
pub struct Shape {
    pub name: &'static str,
    pub role: Role,
    pub parts: &'static [&'static str],
    pub parameters: &'static [&'static str],
}

pub const SHAPES: &[Shape] = &[
    Shape { name: "whisper", role: Role::Listen, parts: &["encoder", "decoder", "words"], parameters: &["quiet", "loudness"] },
    Shape { name: "kokoro", role: Role::Speak, parts: &["voice-maker", "voice", "phonemes"], parameters: &["voice", "speed"] },
];

/// What the system's own listener and voices know.
const OF_THE_SYSTEM: [&str; 3] = ["voice", "speed", "away"];

/// The ways a server is asked to hear or to speak (`think` has the endpoint files' own).
pub const APIS: [(&str, Role); 2] = [("transcriptions", Role::Listen), ("speech", Role::Speak)];

/// The licences whose files may be fetched. Another is looked at first by a person, and added here.
const LICENCES: [&str; 5] = ["Apache-2.0", "MIT", "BSD-3-Clause", "CC-BY-4.0", "CC0-1.0"];

/// The most one file may weigh: 8 GB.
const LARGEST: u64 = 8_000_000_000;

impl Model {
    /// The model in this file, or every mistake in it.
    pub fn read(id: &str, text: &str) -> Result<Model, Vec<String>> {
        let outline = outline::read_repeating(text);
        let mut reader = Reader { id, problems: outline.problems.iter().map(|(line, problem)| format!("{id}, line {line}: {problem}")).collect() };
        let mut model = Model { id: id.into(), name: String::new(), about: outline.about.clone(), roles: Vec::new(), runs: Runs::System, shape: String::new(), languages: Vec::new(), licence: String::new(), memory: 0, parameters: Vec::new(), files: Vec::new(), program: String::new(), api: String::new(), address: String::new(), model: String::new(), key_from: String::new(), not_in_a_page: String::new() };
        let mut from = String::new();
        let sections = |name: &'static str| outline.sections.iter().filter(move |section| section.name == name);
        match sections("model").collect::<Vec<_>>()[..] {
            [section] => from = reader.model(section, &mut model),
            _ => reader.problems.push(format!("{id}: `## model` is there once")),
        }
        for section in sections("parameter") {
            model.parameters.extend(reader.parameter(section));
        }
        for section in sections("file") {
            model.files.extend(reader.file(section, &from, &model.licence));
        }
        for section in outline.sections.iter().filter(|section| !["model", "parameter", "file"].contains(&section.name.as_str())) {
            reader.at(section.number, format!("`## {}` is not a section of a model (model, parameter, file)", section.name));
        }
        reader.problems.extend(model.problems());
        if reader.problems.is_empty() { Ok(model) } else { Err(reader.problems) }
    }

    /// What can be set of every server that thinks: a file of `## parameter`s alone.
    pub fn read_parameters(id: &str, text: &str) -> Result<Vec<Parameter>, Vec<String>> {
        let outline = outline::read_repeating(text);
        let mut reader = Reader { id, problems: outline.problems.iter().map(|(line, problem)| format!("{id}, line {line}: {problem}")).collect() };
        let parameters = outline.sections.iter().filter_map(|section| match section.name.as_str() {
            "parameter" => reader.parameter(section),
            other => {
                reader.at(section.number, format!("`## {other}` is not a section of this file (parameter)"));
                None
            }
        });
        let parameters = parameters.collect();
        if reader.problems.is_empty() { Ok(parameters) } else { Err(reader.problems) }
    }

    /// What is wrong with the model as a whole.
    fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        let mut say = |problem: String| problems.push(format!("{}: {problem}", self.id));
        if self.about.is_empty() {
            say("says first, in a line, what it is".into());
        }
        if self.roles.is_empty() {
            say("`role` is listen, speak or think".into());
        }
        if self.name.is_empty() {
            say("`name` is what a person calls it".into());
        }
        let mut keys: Vec<&str> = self.parameters.iter().map(|one| one.key.as_str()).collect();
        keys.sort();
        if keys.windows(2).any(|two| two[0] == two[1]) {
            say("two parameters have the same `key`".into());
        }
        let known: Option<&[&str]> = match self.runs {
            Runs::System => Some(&OF_THE_SYSTEM),
            Runs::Here => Some(SHAPES.iter().find(|shape| shape.name == self.shape).map_or(&[], |shape| shape.parameters)),
            // A server is given each by its key, whatever it is.
            Runs::Server | Runs::Command | Runs::Plug => None,
        };
        for key in keys.iter().filter(|key| known.is_some_and(|known| !known.contains(key))) {
            say(format!("nothing here knows a parameter `{key}` ({})", known.unwrap_or_default().join(", ")));
        }
        match self.runs {
            Runs::Here => problems.extend(self.problems_here()),
            _ if !self.files.is_empty() => say("only a model that runs here has files".into()),
            Runs::Server => problems.extend(self.problems_of_a_server()),
            Runs::Plug if self.program.is_empty() => say("`program` is the line that runs it".into()),
            Runs::Plug if self.roles.contains(&Role::Think) || self.roles.len() != 1 => say("a plug has one role, listen or speak".into()),
            Runs::Command => say("a program only thinks, and what thinks has an `## endpoint`".into()),
            _ => {}
        }
        problems
    }

    fn problems_here(&self) -> Vec<String> {
        let id = &self.id;
        let Some(shape) = SHAPES.iter().find(|shape| shape.name == self.shape) else {
            return vec![format!("{id}: `shape` is one this app has code for: {}", SHAPES.iter().map(|shape| shape.name).collect::<Vec<_>>().join(", "))];
        };
        let mut problems = Vec::new();
        if self.roles != [shape.role] {
            problems.push(format!("{id}: `shape: {}` is for the role {}", shape.name, shape.role.name()));
        }
        for part in shape.parts.iter().filter(|part| !self.files.iter().any(|file| file.part == **part)) {
            problems.push(format!("{id}: a file with `part: {part}` is missing"));
        }
        for file in self.files.iter().filter(|file| !shape.parts.contains(&file.part.as_str())) {
            problems.push(format!("{id}: `part: {}` is none of {}", file.part, shape.parts.join(", ")));
        }
        for file in self.files.iter().filter(|file| file.part == "voice" && (file.name.is_empty() || file.language.is_empty())) {
            problems.push(format!("{id}: a voice has a `name` and a `language` ({})", file.address));
        }
        problems
    }

    fn problems_of_a_server(&self) -> Vec<String> {
        let id = &self.id;
        let mut problems = Vec::new();
        match APIS.iter().find(|(api, _)| *api == self.api) {
            Some((_, role)) if self.roles == [*role] => {}
            Some((api, role)) => problems.push(format!("{id}: `api: {api}` is for the role {}", role.name())),
            None => problems.push(format!("{id}: `api` is transcriptions (to listen) or speech (to speak); a server that thinks is an endpoint file, `models/<name>.md`")),
        }
        if !(self.address.starts_with("http://") || self.address.starts_with("https://")) || self.address.contains(['@', '?', '#', ' ']) {
            problems.push(format!("{id}: `address` starts with https://, or with http:// when it is this machine, up to the version, with no name, password or question in it"));
        }
        if self.model.is_empty() {
            problems.push(format!("{id}: `model` is the model's name, as its server knows it"));
        }
        problems
    }

    /// All its files together, in bytes; two of the same count once.
    pub fn bytes(&self) -> u64 {
        let mut seen = Vec::new();
        self.files.iter().filter(|file| !seen.contains(&&file.sha256) && { seen.push(&file.sha256); true }).map(|file| file.size).sum()
    }

    /// The hosts its files are at, each once, and the licences they are under.
    pub fn hosts(&self) -> Vec<&str> {
        let mut hosts: Vec<&str> = self.files.iter().filter_map(|file| host(&file.address)).collect();
        hosts.sort();
        hosts.dedup();
        hosts
    }

    pub fn licences(&self) -> Vec<&str> {
        let mut licences: Vec<&str> = self.files.iter().map(|file| file.licence.as_str()).collect();
        licences.sort();
        licences.dedup();
        licences
    }

    /// Whether it says that it knows a language (`en-US`); one that says nothing may.
    pub fn knows(&self, language: &str) -> bool {
        let tongue = language.split(['-', '_']).next().unwrap_or_default();
        self.languages.is_empty() || self.languages.iter().any(|known| known.eq_ignore_ascii_case(tongue))
    }
}

/// `huggingface.co` of `https://huggingface.co/...`.
pub fn host(address: &str) -> Option<&str> {
    address.split_once("://")?.1.split('/').next().filter(|host| !host.is_empty())
}

struct Reader<'a> {
    id: &'a str,
    problems: Vec<String>,
}

impl Reader<'_> {
    fn at(&mut self, line: usize, problem: String) {
        self.problems.push(format!("{}, line {line}: {problem}", self.id));
    }

    /// The lines of `## model`; gives the folder its files are in.
    fn model(&mut self, section: &Section, model: &mut Model) -> String {
        let mut from = String::new();
        for line in &section.lines {
            let value = line.value.clone().unwrap_or_default();
            match line.key.as_str() {
                "name" => model.name = value,
                "role" => {
                    for name in list(&value) {
                        match Role::named(&name) {
                            Some(role) => model.roles.push(role),
                            None => self.at(line.number, format!("`{name}` is not a role (listen, speak, think)")),
                        }
                    }
                }
                "runs" => match RUNS.iter().find(|(name, _)| *name == value) {
                    Some((_, runs)) => model.runs = *runs,
                    None => self.at(line.number, "`runs` is system, here, server or plug".into()),
                },
                "format" if value == "onnx" => {}
                "format" => self.at(line.number, "`format` is onnx: the one this app reads".into()),
                "shape" => model.shape = value,
                "languages" => model.languages = list(&value),
                "licence" => model.licence = self.licence(line, value),
                "memory" => match value.strip_suffix("MB").and_then(|number| number.trim().parse().ok()) {
                    Some(memory) => model.memory = memory,
                    None => self.at(line.number, "`memory` is a number of MB, e.g. 600 MB".into()),
                },
                "gpu" if ["no", "helps", "needed"].contains(&value.as_str()) => {}
                "gpu" => self.at(line.number, "`gpu` is no, helps or needed".into()),
                "from" => from = self.address(line, value),
                "program" => model.program = value,
                "api" => model.api = value,
                "address" => model.address = value.trim_end_matches('/').into(),
                "model" => model.model = value,
                "key" if is_variable(&value) => model.key_from = value,
                "key" => self.at(line.number, "`key` is the name of an environment variable (LIKE_THIS) that holds the key, never the key itself".into()),
                "not-in-a-page" => model.not_in_a_page = value,
                other => self.at(line.number, format!("`{other}` is not something a model has")),
            }
        }
        from
    }

    fn parameter(&mut self, section: &Section) -> Option<Parameter> {
        let mut one = Parameter { key: String::new(), role: None, name: String::new(), about: String::new(), kind: Kind::Words, default: String::new(), unit: String::new(), only: None, is_behind: false };
        let (mut kind, mut least, mut most, mut step, mut choices) = (String::new(), None, None, None, Vec::new());
        for line in &section.lines {
            let value = line.value.clone().unwrap_or_default();
            match line.key.as_str() {
                "key" => one.key = value,
                "role" => match Role::named(&value) {
                    Some(role) => one.role = Some(role),
                    None => self.at(line.number, format!("`{value}` is not a role (listen, speak, think)")),
                },
                "name" => one.name = value,
                "about" => one.about = value,
                "kind" => kind = value,
                "least" => least = value.parse().ok(),
                "most" => most = value.parse().ok(),
                "step" => step = value.parse().ok(),
                "choices" => choices = list(&value),
                "default" => one.default = value,
                "unit" => one.unit = value,
                "behind" if value == "more" => one.is_behind = true,
                "only" if value == "page" => one.only = Some(Only::Page),
                "only" if value == "device" => one.only = Some(Only::Device),
                other => self.at(line.number, format!("`{other}` is not something a parameter has, or not with that value")),
            }
        }
        let before = self.problems.len();
        one.kind = match (kind.as_str(), least, most, step) {
            ("number", Some(least), Some(most), Some(step)) if least < most && step > 0. => Kind::Number { least, most, step },
            ("number", ..) => {
                self.at(section.number, "a number has `least`, a higher `most`, and a `step`".into());
                Kind::Words
            }
            ("one-of", ..) if choices.len() > 1 => Kind::OneOf(choices),
            ("one-of", ..) => {
                self.at(section.number, "`one-of` has `choices`, two or more".into());
                Kind::Words
            }
            ("switch", ..) => Kind::Switch,
            ("voice", ..) => Kind::Voice,
            ("words", ..) => Kind::Words,
            _ => {
                self.at(section.number, "`kind` is number, one-of, switch, voice or words".into());
                Kind::Words
            }
        };
        if !outline::is_name(&one.key.replace('_', "-")) || one.name.is_empty() || one.about.is_empty() {
            self.at(section.number, "a parameter has a `key` in lower case, a `name`, and what it is for (`about`)".into());
        }
        let default = std::mem::take(&mut one.default);
        if !default.is_empty()
            && let Err(problem) = one.check(&default, &[])
        {
            self.at(section.number, format!("its `default` cannot be: {problem}"));
        }
        one.default = default;
        (self.problems.len() == before).then_some(one)
    }

    fn file(&mut self, section: &Section, from: &str, licence: &str) -> Option<File> {
        let (mut path, mut folder) = (String::new(), from.to_string());
        let mut file = File { part: String::new(), name: String::new(), language: String::new(), licence: licence.into(), address: String::new(), size: 0, sha256: String::new() };
        let before = self.problems.len();
        for line in &section.lines {
            let value = line.value.clone().unwrap_or_default();
            match line.key.as_str() {
                "part" => file.part = value,
                "name" => file.name = value,
                "language" => file.language = value,
                "licence" => file.licence = self.licence(line, value),
                "from" => folder = self.address(line, value),
                "path" => path = value,
                "size" => file.size = value.parse().unwrap_or(0),
                "sha256" => file.sha256 = value,
                other => self.at(line.number, format!("`{other}` is not something a file has")),
            }
        }
        if file.part.is_empty() {
            self.at(section.number, "`part` says what the file is to its shape".into());
        }
        if file.licence.is_empty() {
            self.at(section.number, "the file, or its model, says its `licence`".into());
        }
        if folder.is_empty() || !is_path(&path) {
            self.at(section.number, "a file has a `path` of plain names, and its model or itself a `from`".into());
        }
        if !(1..=LARGEST).contains(&file.size) {
            self.at(section.number, "`size` is the file's bytes".into());
        }
        if file.sha256.len() != 64 || !file.sha256.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)) {
            self.at(section.number, "`sha256` is the file's SHA-256, 64 letters a-f and digits: without it nobody can tell that it is the right one".into());
        }
        file.address = format!("{folder}{path}");
        (self.problems.len() == before).then_some(file)
    }

    fn licence(&mut self, line: &Line, value: String) -> String {
        if !LICENCES.contains(&value.as_str()) {
            self.at(line.number, format!("`{value}` is not a licence files are fetched under ({})", LICENCES.join(", ")));
        }
        value
    }

    /// A folder to fetch from: `https://`, or this machine itself.
    fn address(&mut self, line: &Line, value: String) -> String {
        let is_plain = value.bytes().all(|byte| byte.is_ascii_graphic()) && !value.contains(['?', '#', '@', '\\', '"', '\'']);
        let is_safe = value.starts_with("https://") || value.starts_with("http://127.0.0.1:");
        if !is_safe || !is_plain || !value.ends_with('/') || host(&value).is_none() {
            self.at(line.number, "`from` is a folder at https://, ending in /".into());
        }
        value
    }
}

fn list(value: &str) -> Vec<String> {
    value.split(',').map(str::trim).filter(|one| !one.is_empty()).map(String::from).collect()
}

/// `onnx/model.onnx`: names of plain letters, none of them `..`.
fn is_path(path: &str) -> bool {
    let is_plain = |name: &str| !name.is_empty() && !name.starts_with('.') && name.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte));
    path.split('/').all(is_plain)
}

fn is_variable(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_uppercase()) && name.bytes().all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_')
}

#[cfg(test)]
mod tests {
    use super::*;

    const VOICE: &str = "Speaks.\n\n## model\n- name: Server\n- role: speak\n- runs: server\n- api: speech\n- address: http://127.0.0.1:9000/v1/\n- model: m\n";

    fn why(text: &str) -> String {
        Model::read("mine", text).unwrap_err().join("\n")
    }

    #[test]
    fn a_plug_names_its_program_has_one_role_and_any_parameter() {
        let plug = |lines: &str| format!("Speaks.\n\n## model\n- name: Tones\n- runs: plug\n{lines}\n## parameter\n- key: tone\n- name: Tone\n- about: How it sounds\n- kind: words\n");
        let model = Model::read("tones", &plug("- role: speak\n- program: /bin/tones voice\n")).unwrap();
        assert_eq!((model.runs, model.program.as_str(), model.parameters[0].key.as_str()), (Runs::Plug, "/bin/tones voice", "tone"));
        assert!(why(&plug("- role: speak\n")).contains("`program`"));
        assert!(why(&plug("- role: think\n- program: x\n")).contains("one role"));
        assert!(why(&plug("- role: listen, speak\n- program: x\n")).contains("one role"));
    }

    #[test]
    fn a_server_of_your_own_is_a_few_lines_and_may_have_any_parameter() {
        let model = Model::read("mine", &format!("{VOICE}\n## parameter\n- key: exaggeration\n- name: Exaggeration\n- about: How lively it is\n- kind: number\n- least: 0\n- most: 1\n- step: 0.1\n")).unwrap();
        assert_eq!((model.address.as_str(), model.parameters[0].key.as_str()), ("http://127.0.0.1:9000/v1", "exaggeration"));
        assert_eq!(model.roles, [Role::Speak]);
        assert!(model.knows("pl-PL"), "it does not say which languages");
    }

    #[test]
    fn each_mistake_is_named_with_its_line() {
        assert!(why("## model\n- role: sing\n").contains("mine, line 2: `sing` is not a role"));
        assert!(why(&VOICE.replace("speech", "transcriptions")).contains("is for the role listen"));
        assert!(why(&VOICE.replace("http://127", "http://me:pw@127")).contains("no name, password"));
        assert!(why(&format!("{VOICE}- key: sk-12345\n")).contains("never the key itself"));
        assert!(why(&format!("{VOICE}\n## parameter\n- key: a\n- name: A\n- about: a\n- kind: number\n")).contains("a number has `least`"));
        assert!(why(&format!("{VOICE}\n## file\n- part: x\n")).contains("only a model that runs here has files") || why(&format!("{VOICE}\n## file\n- part: x\n")).contains("`size` is"));
    }

    fn here(file: &str) -> String {
        let of = |part: &str| format!("\n## file\n- part: {part}\n- path: {part}.bin\n- size: 3\n- sha256: {}\n", "a".repeat(64));
        format!("Hears.\n\n## model\n- name: W\n- role: listen\n- runs: here\n- shape: whisper\n- licence: MIT\n- from: https://example.org/m/\n{}{}{file}", of("encoder"), of("decoder"))
    }

    #[test]
    fn a_file_without_a_hash_a_safe_address_or_a_known_licence_is_refused() {
        let good = here(&format!("\n## file\n- part: words\n- path: sub/words.json\n- size: 3\n- sha256: {}\n", "b".repeat(64)));
        let model = Model::read("mine", &good).unwrap();
        assert_eq!(model.files[2].address, "https://example.org/m/sub/words.json");
        assert_eq!((model.bytes(), model.hosts(), model.licences()), (6, vec!["example.org"], vec!["MIT"]), "two files are the same one");
        assert!(why(&good.replace(&"b".repeat(64), "b")).contains("`sha256` is"));
        assert!(why(&good.replace("https://", "http://")).contains("`from` is a folder at https://"));
        assert!(why(&good.replace("MIT", "GPL-3.0")).contains("not a licence files are fetched under"));
        assert!(why(&good.replace("sub/words.json", "../words.json")).contains("`path` of plain names"));
        assert!(why(&here("")).contains("`part: words` is missing"));
        assert!(why(&good.replace("whisper", "dragon")).contains("code for: whisper, kokoro"));
    }
}
