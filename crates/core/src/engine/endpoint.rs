//! An endpoint: where one model is reached, and in which API. The person's
//! own file; the app ships none.
//!
//! ```markdown
//! The model on this machine.
//!
//! ## endpoint
//! - api: chat
//! - address: http://127.0.0.1:8873/v1
//! - model: the-models-name
//! - key: MY_MODEL_KEY
//! - max_tokens: 4096
//! - holds: 131072
//! ```
//!
//! `key` is the *name* of an environment variable that holds the key, never
//! the key. The host reads the variable when it sends a request, so no key
//! is ever in a file, in a run, or inside an instance.
//!
//! The most an answer may be is written with the API's own key, so the file
//! says what the request will say: `max_tokens` or `max_completion_tokens`
//! for `chat`, `max_tokens` for `messages`, `max_output_tokens` for
//! `responses`. Left out, the request sends the API's first key with 8192.
//!
//! `holds` is how much the model can have in front of it at once, in
//! tokens: everything it reads and the answer it writes. With it, a long run
//! is shortened before it no longer fits (`shorten.rs`). Without it, the app
//! cannot know, and a run is shortened only when the person asks.
//!
//! What its server said of that, the app writes beside it as `says_holds`: it
//! goes before `holds`, which is what was filled in when nobody had said.
//! So it does with `takes_tools`, yes or no: whether that server takes tools,
//! which is asked once the person wants the chat's calls to go so.
//!
//! What thinks is written in this one form, whatever it is. A server whose
//! key the person types into the app says `key: asked`: the key is then with
//! the app alone, in no file and in no variable. `sees: pictures` and
//! `makes: pictures` say what its server said of the model.
//!
//! A program on this computer says `api: command` and either `command`, a
//! line as typed in a terminal, or `program` and `arguments`, which no shell
//! reads (`Program`). The ones the app offers are such files too
//! (`models/fm/model.md`).
//!
//! `for: steps` says that it is no model for an agent: it is asked one
//! short question that code can judge, and thinks for nobody.
//!
//! Reading has two steps: `read` turns the lines into an `Endpoint` (and
//! notes each line it cannot use, with its number), then `validate` checks
//! the finished object. A file with any mistake is refused whole.

use super::wire;
use crate::ui::outline;
use serde::{Deserialize, Serialize};

/// The most an answer may be, in tokens, when the file does not say.
pub const DEFAULT_MOST: u32 = 8192;

/// What `key` says where the person types the key into the app.
pub const ASKED: &str = "asked";

/// What `sees` and `makes` say.
const PICTURES: &str = "pictures";

/// A program that is started as it is, with no shell in between: what is in
/// its arguments is never a command.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Program {
    /// Its file's name, `fm`: looked for in the PATH, then in the usual folders.
    pub file: String,
    /// What it is given, as it would be typed (`split`).
    #[serde(default)]
    pub arguments: String,
    /// What it is given to say whether it is ready, and how the line begins
    /// that it says then.
    /// Its exit code is not used: one says it is not well when only another
    /// of its models is missing.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub check: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub check_says: String,
    /// What it is given besides to be shown a picture, `{file}` standing for
    /// the picture's file: `--image {file}`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub picture: String,
    /// What is said to it after the prompt instead, for one that is shown a
    /// picture so: `@{file}`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub picture_says: String,
    /// All it is given instead of `arguments`, for a run to go on inside its
    /// own session: it then writes what it does, a line of JSON for each.
    /// `{address}` stands for where the engine's tools are, `{instructions}`
    /// for the file of its instructions; the key to the tools is in the
    /// variable `DRY_TOOLS_KEY` (`wire/session.rs`). `{model}` and `{id}`
    /// stand in it for the file's `model` and for a session it goes on with;
    /// one that says `--input-format stream-json` stays open after its reply.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub session: String,
    /// All it is given instead for a run in which it works with the tools it
    /// brings itself, as it does in a terminal: it then reads and writes a
    /// line of JSON for each thing said, and asks there before it does what
    /// it has to ask about. Beside the two of `session`, `{mode}` stands for
    /// how it asks, `{model}` for the model picked and `{id}` for the session
    /// it goes on with; an argument with nothing to stand there is left out.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub own: String,
    /// The ways of asking it knows, the first where none was picked.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub modes: Vec<String>,
    /// How its own screen is opened in a terminal to go on with the session
    /// `{id}`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub screen: String,
    /// What it is given to say whether somebody is signed in: it then ends
    /// with 0. What it writes is not read.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub signed_in: String,
    /// The command by which it says its version, the first line of its output.
    pub version: String,
    /// What it is given to count the tokens of what is on its input: it then
    /// writes the number alone.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub count: String,
    /// The variables it does not get of those this app has, split at blanks:
    /// one may let it do more than its arguments do. `NAME_*` is every one
    /// that begins so.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub without: String,
    /// The variables it is given besides, `NAME=value`, split at blanks.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub with: String,
    /// Nothing given to it leaves this computer.
    #[serde(default)]
    pub stays_here: bool,
    /// What it can still do with its own tools: a sentence, or the key of one
    /// in the app's words.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub left: String,
}

impl Program {
    /// The arguments one by one, as the program is given them.
    pub fn each_argument(&self) -> Vec<String> {
        split(&self.arguments)
    }

    /// The whole line, for the person to read and to say yes to: all it is
    /// started with, and what is kept from it.
    pub fn line(&self) -> String {
        let count = if self.count.is_empty() { String::new() } else { format!("; {} {}", self.file, self.count) };
        let picture = [&self.picture, &self.picture_says].into_iter().filter(|given| !given.is_empty()).map(|given| format!("; with a picture: {given}")).collect::<String>();
        let without = if self.without.is_empty() { String::new() } else { format!(" (without {})", self.without) };
        let with = if self.with.is_empty() { String::new() } else { format!(" (with {})", self.with) };
        let session = if self.session.is_empty() { String::new() } else { format!("; in a run: {} {}", self.file, self.session) };
        format!("{}{picture}{count}{session}{without}{with}", format!("{} {}", self.file, self.arguments).trim_end())
    }

    /// Of these variables, the names of those it does not get.
    pub fn left_out(&self, there: impl IntoIterator<Item = String>) -> Vec<String> {
        let is_left = |name: &String| self.without.split_whitespace().any(|one| one.strip_suffix('*').map_or(one == name, |begins| !begins.is_empty() && name.starts_with(begins)));
        there.into_iter().filter(is_left).collect()
    }

    /// The variables it is given besides, each with its value.
    pub fn variables(&self) -> Vec<(String, String)> {
        self.with.split_whitespace().filter_map(|one| one.split_once('=')).map(|(name, value)| (name.to_string(), value.to_string())).collect()
    }
}

/// What switches off every question of a program that works with its own
/// tools, as such programs spell it: small letters alone are compared.
const NEVER_ASKS: [&str; 4] = ["bypasspermissions", "dangerouslyskippermissions", "allowdangerouslyskippermissions", "dangerouslybypassapprovalsandsandbox"];

impl Program {
    /// Why its line for a run with its own tools is not used: it would do
    /// everything and ask nothing. dry offers no such run.
    pub fn never_asks(&self) -> Option<String> {
        let given = split(&self.own);
        let named = given.iter().flat_map(|one| one.split('=')).chain(self.modes.iter().map(String::as_str));
        let bare = |text: &str| text.chars().filter(char::is_ascii_alphabetic).collect::<String>().to_ascii_lowercase();
        let found = named.into_iter().find(|text| NEVER_ASKS.contains(&bare(text).as_str()))?;
        Some(format!("`{found}` lets the program do everything and ask nothing, which no run here does"))
    }
}

/// A line as its words, as a person types them: `a "" 'b c'` is three. What is
/// between two quotes is as it stands; nothing else means anything here.
pub fn split(line: &str) -> Vec<String> {
    let (mut words, mut word, mut quote) = (Vec::new(), None::<String>, None);
    for letter in line.chars() {
        match quote {
            Some(open) if letter == open => quote = None,
            None if letter == '"' || letter == '\'' => {
                quote = Some(letter);
                word.get_or_insert_default();
            }
            None if letter.is_whitespace() => words.extend(word.take()),
            _ => word.get_or_insert_default().push(letter),
        }
    }
    words.extend(word);
    words
}

/// One model endpoint, read from its file.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Endpoint {
    /// The file's name, without `.md`.
    pub name: String,
    /// What it is: the file's first words.
    pub about: String,
    /// What a person calls it, or the key of that in the app's words. Left
    /// out, it is called as its server calls the model.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
    /// Which API it speaks: a wire's name (see `wire::WIRES`).
    pub api: String,
    /// Where it is, up to and including the version: `https://host/v1`.
    pub address: String,
    /// The model's name, as the server knows it.
    pub model: String,
    /// The environment variable that holds the key, when one is needed.
    pub key_from: Option<String>,
    /// The most an answer may be, in tokens. (`alias`: a run kept before
    /// the file used the API's own key calls it `most`.)
    #[serde(alias = "most")]
    pub limit: u32,
    /// The key the file wrote it with (`max_tokens`). `None`: the file gave
    /// none, so the request uses the API's first. (`default`: a kept run
    /// from before has no such field.)
    #[serde(default)]
    pub limit_key: Option<String>,
    /// The most the model can have in front of it at once, in tokens.
    /// `None`: the file does not say.
    #[serde(default)]
    pub holds: Option<u32>,
    /// The same as its server said it, in its list or when it refused a
    /// prompt that was too long.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub says_holds: Option<u32>,
    /// Whether its server takes tools in the chat, as it showed when it was
    /// asked with one. `None`: it was not asked yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub takes_tools: Option<bool>,
    /// The program that is the model, for the `command` API: `claude -p`.
    /// It is run on this machine, the prompt on its input. `None` for an
    /// API reached at an address.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    /// The same for a program started with no shell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub program: Option<Program>,
    /// The person types its key into the app: it is with the app alone.
    #[serde(default, skip_serializing_if = "is_no")]
    pub asks_key: bool,
    #[serde(default, skip_serializing_if = "is_no")]
    pub sees_pictures: bool,
    #[serde(default, skip_serializing_if = "is_no")]
    pub makes_pictures: bool,
    /// How many requests it answers at once, where the file says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_once: Option<u32>,
    /// It is for one short step that somebody else's work needs, and thinks
    /// for no agent.
    #[serde(default, skip_serializing_if = "is_no")]
    pub only_steps: bool,
}

fn is_no(it: &bool) -> bool {
    !it
}

impl Endpoint {
    /// An endpoint from its file's text, or every mistake in it.
    pub fn read(name: &str, text: &str) -> Result<Endpoint, Vec<String>> {
        let (endpoint, mut problems) = Endpoint::parse(name, text);
        if let Err(more) = endpoint.validate() {
            problems.extend(more);
        }
        if problems.is_empty() { Ok(endpoint) } else { Err(problems) }
    }

    /// The endpoint the lines of the file say, as far as they say it, and
    /// each line that could not be used, with its number. Nothing is
    /// checked across lines here except what only lines can show: that the
    /// answer limit is written once.
    fn parse(name: &str, text: &str) -> (Endpoint, Vec<String>) {
        let outline = outline::read_with_underscores(text);
        let mut problems: Vec<String> = outline.problems.iter().map(|(line, problem)| format!("{name}, line {line}: {problem}")).collect();
        let mut endpoint = Endpoint {
            name: name.to_string(),
            about: outline.about.clone(),
            limit: DEFAULT_MOST,
            ..Endpoint::default()
        };
        // The lines that wrote the limit, and the lines that wrote `most`
        // (which no API takes): `api` may come after them, so what to say
        // about them waits until every line is read.
        let mut limit_lines: Vec<usize> = Vec::new();
        let mut most_lines: Vec<usize> = Vec::new();
        // (`flat_map`: the lines of every `## endpoint` section, one after another.)
        let lines = outline.sections.iter().filter(|section| section.name == "endpoint").flat_map(|section| &section.lines);
        for line in lines {
            let value = line.value.clone().unwrap_or_default();
            match line.key.as_str() {
                "api" => endpoint.api = value,
                "address" => endpoint.address = value.trim_end_matches('/').to_string(),
                "model" => endpoint.model = value,
                "title" => endpoint.title = value,
                "command" => endpoint.command = Some(value),
                "program" => endpoint.program.get_or_insert_default().file = value,
                "arguments" => endpoint.program.get_or_insert_default().arguments = value,
                "check" => endpoint.program.get_or_insert_default().check = value,
                "check_says" => endpoint.program.get_or_insert_default().check_says = value,
                "count" => endpoint.program.get_or_insert_default().count = value,
                "picture" | "picture_says" if !value.contains("{file}") => problems.push(format!("{name}, line {}: `{}` has {{file}} where the picture's file goes", line.number, line.key)),
                "picture" => {
                    endpoint.program.get_or_insert_default().picture = value;
                    endpoint.sees_pictures = true;
                }
                "picture_says" => {
                    endpoint.program.get_or_insert_default().picture_says = value;
                    endpoint.sees_pictures = true;
                }
                "session" => endpoint.program.get_or_insert_default().session = value,
                "own" => endpoint.program.get_or_insert_default().own = value,
                "modes" => endpoint.program.get_or_insert_default().modes = value.split(',').map(|mode| mode.trim().to_string()).filter(|mode| !mode.is_empty()).collect(),
                "screen" => endpoint.program.get_or_insert_default().screen = value,
                "signed_in" => endpoint.program.get_or_insert_default().signed_in = value,
                "version" => endpoint.program.get_or_insert_default().version = value,
                "without" => endpoint.program.get_or_insert_default().without = value,
                "with" if value.split_whitespace().any(|one| !one.split_once('=').is_some_and(|(variable, _)| is_variable_name(variable))) => problems.push(format!("{name}, line {}: `with` is NAME=value, one after the other", line.number)),
                "with" => endpoint.program.get_or_insert_default().with = value,
                "leaves" if value == "nothing" => endpoint.program.get_or_insert_default().stays_here = true,
                "leaves" => problems.push(format!("{name}, line {}: `leaves` is nothing, or is left out: then what is given to it goes to its maker", line.number)),
                "left" => endpoint.program.get_or_insert_default().left = value,
                "sees" if value == PICTURES => endpoint.sees_pictures = true,
                "makes" if value == PICTURES => endpoint.makes_pictures = true,
                "sees" | "makes" => problems.push(format!("{name}, line {}: `{}` is pictures, or is left out", line.number, line.key)),
                "for" if value == "steps" => endpoint.only_steps = true,
                "for" => problems.push(format!("{name}, line {}: `for` is steps, or is left out: then it thinks for agents", line.number)),
                "at_once" => match value.parse::<u32>() {
                    Ok(most) if (1..=16).contains(&most) => endpoint.at_once = Some(most),
                    _ => problems.push(format!("{name}, line {}: `at_once` is a number from 1 to 16", line.number)),
                },
                "key" if value == ASKED => endpoint.asks_key = true,
                // (`"key" if ...`: this arm only when the test holds too; the
                // next `"key"` arms take the rest.)
                "key" if value.is_empty() => problems.push(format!(
                    "{name}, line {}: `key` is empty: give the name of the environment variable that holds the key, or leave the line out",
                    line.number
                )),
                "key" if is_variable_name(&value) => endpoint.key_from = Some(value),
                "key" => problems.push(format!(
                    "{name}, line {}: `key` is the name of an environment variable (LIKE_THIS) that holds the key, or `asked` when the person types it into the app, never the key itself",
                    line.number
                )),
                "most" => most_lines.push(line.number),
                limit if wire::is_limit_key(limit) => {
                    if let Some(first) = limit_lines.first() {
                        problems.push(format!("{name}, line {}: the answer limit is written once (it is already on line {first})", line.number));
                        continue;
                    }
                    limit_lines.push(line.number);
                    match value.parse::<u32>() {
                        Ok(number) if number > 0 => {
                            endpoint.limit = number;
                            endpoint.limit_key = Some(limit.to_string());
                        }
                        _ => problems.push(format!("{name}, line {}: `{limit}` is a number of tokens above 0", line.number)),
                    }
                }
                "holds" => match value.parse::<u32>() {
                    Ok(holds) if holds > 0 => endpoint.holds = Some(holds),
                    _ => problems.push(format!("{name}, line {}: `holds` is a number of tokens above 0", line.number)),
                },
                "says_holds" => match value.parse::<u32>() {
                    Ok(holds) if holds > 0 => endpoint.says_holds = Some(holds),
                    _ => problems.push(format!("{name}, line {}: `says_holds` is a number of tokens above 0", line.number)),
                },
                "takes_tools" => match value.as_str() {
                    "yes" | "no" => endpoint.takes_tools = Some(value == "yes"),
                    _ => problems.push(format!("{name}, line {}: `takes_tools` is yes or no; left out, its server is asked when it matters", line.number)),
                },
                other => problems.push(format!(
                    "{name}, line {}: `{other}` is not something an endpoint has (title, api, address, model, command, program, arguments, check, check_says, picture, picture_says, session, own, modes, screen, signed_in, version, count, without, with, leaves, left, key, holds, says_holds, takes_tools, sees, makes, at_once, for, and the answer limit: max_tokens, max_completion_tokens or max_output_tokens)",
                    line.number
                )),
            }
        }
        // `most` was this app's own word for the limit; the file says the API's.
        let instead = match wire::named(&endpoint.api) {
            Ok(wire) => wire.limit_keys().iter().map(|key| format!("`{key}`")).collect::<Vec<_>>().join(" or "),
            Err(_) => "the API's own key (`max_tokens` or `max_completion_tokens` for chat, `max_tokens` for messages, `max_output_tokens` for responses)".to_string(),
        };
        for number in most_lines {
            problems.push(format!("{name}, line {number}: `most` is not a key any more: write the answer limit with {instead}"));
        }
        (endpoint, problems)
    }

    /// Every mistake in a finished endpoint, or `Ok` when it can be used:
    /// a known API whose own rules it keeps (the answer limit's key is one
    /// it takes), an address, no `@` in it, a `holds` above the limit, and a
    /// model.
    pub fn validate(&self) -> Result<(), Vec<String>> {
        let name = &self.name;
        let mut problems = Vec::new();
        match wire::named(&self.api) {
            Ok(wire) => problems.extend(wire.problems(self).into_iter().map(|problem| format!("{name}: {problem}"))),
            Err(problem) => problems.push(format!("{name}: {problem}")),
        }
        // A program has no address, and names its own model in its command.
        if self.api == wire::command::NAME {
            if let Some(why) = self.program.as_ref().and_then(Program::never_asks) {
                problems.push(format!("{name}: {why}"));
            }
            if !self.address.is_empty() {
                problems.push(format!("{name}: a command has no `address`; the program is in `command`"));
            }
            if self.key_from.is_some() || self.asks_key {
                problems.push(format!("{name}: a program finds its key itself; `key` is for a server"));
            }
            if self.holds.is_some_and(|holds| holds <= self.limit) {
                problems.push(format!("{name}: `holds` counts the answer too, so it is more than `{}` ({})", self.limit_written(), self.limit));
            }
            return if problems.is_empty() { Ok(()) } else { Err(problems) };
        }
        if self.command.is_some() || self.program.is_some() {
            problems.push(format!("{name}: a program (`command`, `program`) is for the command API; `{}` is reached at its `address`", self.api));
        }
        if !self.address.starts_with("http://") && !self.address.starts_with("https://") {
            problems.push(format!("{name}: `address` starts with http:// or https://"));
        }
        // An address with `@` carries a name and password (`http://me:secret@host`),
        // which would then show in every message that names the address.
        if self.address.contains('@') {
            problems.push(format!("{name}: `address` holds no name or password (no `@`); give the key with `key`"));
        }
        if self.holds.is_some_and(|holds| holds <= self.limit) {
            problems.push(format!("{name}: `holds` counts the answer too, so it is more than `{}` ({})", self.limit_written(), self.limit));
        }
        if self.model.is_empty() {
            problems.push(format!("{name}: `model` is the model's name, as its server knows it"));
        }
        if problems.is_empty() { Ok(()) } else { Err(problems) }
    }

    /// The program as one line, however it is written; none for a server.
    pub fn line(&self) -> Option<String> {
        self.program.as_ref().map(Program::line).or_else(|| self.command.clone())
    }

    /// The key the answer limit is written with, for a message: the one
    /// the request sends when the API is known, else what the file wrote.
    fn limit_written(&self) -> String {
        match wire::named(&self.api) {
            Ok(wire) => wire::limit_key(wire, self).to_string(),
            Err(_) => self.limit_key.clone().unwrap_or_else(|| "the answer limit".to_string()),
        }
    }

    /// The same endpoint speaking another API: how a run is moved from one
    /// API to another, on a server that speaks several. The limit stays;
    /// its key stays when the new API takes it, and becomes the new API's
    /// first when it does not.
    pub fn speaking(mut self, api: &str) -> Result<Endpoint, String> {
        let wire = wire::named(api)?;
        if self.limit_key.as_deref().is_some_and(|key| !wire.limit_keys().contains(&key)) {
            self.limit_key = Some(wire.limit_keys()[0].to_string());
        }
        self.api = api.to_string();
        Ok(self)
    }
}

/// Whether the text can be an environment variable's name: capital letters,
/// digits and `_`, not starting with a digit. A pasted key never fits.
fn is_variable_name(text: &str) -> bool {
    let fits = text.bytes().all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_');
    fits && text.bytes().next().is_some_and(|first| !first.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_for_short_steps_says_so_and_nothing_else_can_be_said_there() {
        let read = |line: &str| Endpoint::read("m", &format!("## endpoint\n- api: chat\n- address: http://127.0.0.1:1/v1\n- model: m\n{line}"));
        assert_eq!((read("").unwrap().only_steps, read("- for: steps\n").unwrap().only_steps), (false, true));
        assert!(read("- for: ever\n").unwrap_err()[0].contains("`for` is steps"));
    }

    const LOCAL: &str = "The model here.\n\n## endpoint\n- api: chat\n- address: http://127.0.0.1:8873/v1/\n- model: small\n- key: LOCAL_KEY\n- max_tokens: 512\n";

    #[test]
    fn an_endpoint_reads_from_its_file() {
        let endpoint = Endpoint::read("local", LOCAL).unwrap();
        assert_eq!(endpoint.address, "http://127.0.0.1:8873/v1");
        assert_eq!(endpoint.api, "chat");
        assert_eq!(endpoint.model, "small");
        assert_eq!(endpoint.limit, 512);
        assert_eq!(endpoint.limit_key.as_deref(), Some("max_tokens"));
        assert_eq!(endpoint.key_from.as_deref(), Some("LOCAL_KEY"));
    }

    #[test]
    fn a_key_written_in_the_file_is_refused() {
        let problems = Endpoint::read("local", &LOCAL.replace("LOCAL_KEY", "sk-abc123")).unwrap_err();
        assert!(problems[0].contains("never the key itself"), "{problems:?}");
    }

    #[test]
    fn an_empty_key_is_said_as_empty() {
        let problems = Endpoint::read("local", &LOCAL.replace("LOCAL_KEY", "")).unwrap_err();
        assert!(problems[0].contains("`key` is empty"), "{problems:?}");
    }

    #[test]
    fn what_is_missing_or_unknown_is_said() {
        let problems = Endpoint::read("odd", "Odd.\n\n## endpoint\n- api: telepathy\n- speed: fast\n- max_tokens: none\n").unwrap_err();
        for expected in ["`speed` is not something", "`max_tokens` is a number", "telepathy", "`address` starts with", "`model` is the model's name"] {
            assert!(problems.iter().any(|problem| problem.contains(expected)), "{expected}: {problems:?}");
        }
    }

    /// The three that think, each a whole file of the one form: a server whose key is typed, a program the
    /// app offers, and one from before.
    #[test]
    fn one_form_says_a_server_and_a_program() {
        let server = Endpoint::read("far", "There.\n\n## endpoint\n- api: messages\n- address: https://models.example/v1\n- model: large\n- key: asked\n- max_tokens: 16384\n- sees: pictures\n").unwrap();
        assert!((server.asks_key, server.sees_pictures, server.makes_pictures, server.key_from) == (true, true, false, None));
        let program = Endpoint::read("small", "Here.\n\n## endpoint\n- api: command\n- program: small\n- arguments: ask --tools \"\" --model it\n- check: models\n- check_says: it is here\n- leaves: nothing\n- holds: 8192\n- max_tokens: 2048\n- at_once: 1\n").unwrap();
        let what = program.program.clone().unwrap();
        assert_eq!(what.each_argument(), ["ask", "--tools", "", "--model", "it"]);
        assert_eq!((program.line().unwrap().as_str(), program.holds, program.limit, program.at_once, what.stays_here), ("small ask --tools \"\" --model it", Some(8_192), 2_048, Some(1), true));
        assert_eq!(serde_json::from_str::<Endpoint>(&serde_json::to_string(&program).unwrap()).unwrap(), program);
        let line = Endpoint::read("mine", "Here.\n\n## endpoint\n- api: command\n- command: mine -p | tail -1\n").unwrap();
        assert_eq!((line.line().as_deref(), line.program), (Some("mine -p | tail -1"), None));
        for (lines, why) in [("- command: a\n- program: b\n", "one of the two"), ("- program: a b\n", "one word"), ("- program: a\n- key: asked\n", "finds its key itself"), ("- program: a\n- holds: 100\n", "counts the answer too"), ("- program: a\n- leaves: some\n", "`leaves` is nothing")] {
            let problems = Endpoint::read("odd", &format!("Odd.\n\n## endpoint\n- api: command\n{lines}")).unwrap_err();
            assert!(problems.iter().any(|problem| problem.contains(why)), "{lines}: {problems:?}");
        }
    }

    #[test]
    fn an_address_with_a_name_and_password_is_refused() {
        let problems = Endpoint::read("local", &LOCAL.replace("http://127.0.0.1", "http://me:secret@127.0.0.1")).unwrap_err();
        assert!(problems[0].contains("no `@`"), "{problems:?}");
    }

    #[test]
    fn a_line_is_split_as_it_is_typed_and_nothing_in_it_is_a_command() {
        assert_eq!(split(r#"-p --tools "" --say 'be  kind' it"s o"k $(ls); -"#), ["-p", "--tools", "", "--say", "be  kind", "its ok", "$(ls);", "-"]);
        assert_eq!(split("  "), [""; 0]);
    }

    #[test]
    fn the_line_the_person_says_yes_to_has_all_a_program_is_started_with_and_what_is_kept_from_it() {
        let line = |more: &str| Endpoint::read("mine", &format!("Mine.\n\n## endpoint\n- api: command\n- program: mine\n- arguments: -p\n{more}")).unwrap().line().unwrap();
        assert_eq!(line(""), "mine -p");
        assert_eq!(line("- picture: --image {file}\n"), "mine -p; with a picture: --image {file}");
        assert!(Endpoint::read("mine", "Mine.\n\n## endpoint\n- api: command\n- program: mine\n- picture: --image\n").unwrap_err()[0].contains("{file}"));
        assert_eq!(line("- count: tokens\n- without: MINE_MAY\n"), "mine -p; mine tokens (without MINE_MAY)");
        assert_eq!(line("- without: MINE_*\n- with: MINE_WAITS=1 QUIET=1\n"), "mine -p (without MINE_*) (with MINE_WAITS=1 QUIET=1)");
        assert!(Endpoint::read("mine", "Mine.\n\n## endpoint\n- api: command\n- program: mine\n- with: MINE\n").unwrap_err()[0].contains("NAME=value"));
    }

    #[test]
    fn a_variable_is_left_out_by_its_name_or_by_how_it_begins() {
        let program = Program { without: "ONE TWO_* *".into(), with: "A=1 B=x=y".into(), ..Program::default() };
        assert_eq!(program.left_out(["ONE", "ONE_MORE", "TWO_A", "TWO", "PATH"].map(String::from)), ["ONE", "TWO_A"]);
        assert_eq!(program.variables(), [("A".to_string(), "1".to_string()), ("B".to_string(), "x=y".to_string())]);
    }

    #[test]
    fn what_a_model_holds_is_more_than_one_answer() {
        assert_eq!(Endpoint::read("local", LOCAL).unwrap().holds, None);
        assert_eq!(Endpoint::read("local", &format!("{LOCAL}- holds: 8192\n")).unwrap().holds, Some(8192));
        let problems = Endpoint::read("local", &format!("{LOCAL}- holds: 512\n")).unwrap_err();
        assert!(problems[0].contains("more than `max_tokens` (512)"), "{problems:?}");
    }

    #[test]
    fn an_endpoint_can_speak_another_api() {
        let endpoint = Endpoint::read("local", LOCAL).unwrap();
        assert_eq!(endpoint.clone().speaking("messages").unwrap().api, "messages");
        assert!(endpoint.speaking("telepathy").is_err());
    }

    /// An endpoint file whose limit line is `line`, for the API `api`.
    fn file(api: &str, line: &str) -> String {
        format!("The model here.\n\n## endpoint\n- api: {api}\n- address: http://127.0.0.1:8873/v1\n- model: small\n{line}")
    }

    #[test]
    fn each_api_takes_its_own_key_for_the_limit() {
        for (api, key) in [("chat", "max_tokens"), ("chat", "max_completion_tokens"), ("messages", "max_tokens"), ("responses", "max_output_tokens")] {
            let endpoint = Endpoint::read("local", &file(api, &format!("- {key}: 300\n"))).unwrap();
            assert_eq!((endpoint.limit, endpoint.limit_key.as_deref()), (300, Some(key)), "{api} {key}");
            let wire = wire::named(api).unwrap();
            let request = wire.request(&endpoint, wire::Prompt::plain("", &[], &[]));
            assert_eq!(request.body[key], 300, "{api} {key}");
        }
    }

    #[test]
    fn without_a_limit_the_request_sends_the_apis_first_key_with_the_default() {
        for (api, key) in [("chat", "max_tokens"), ("messages", "max_tokens"), ("responses", "max_output_tokens")] {
            let endpoint = Endpoint::read("local", &file(api, "")).unwrap();
            assert_eq!((endpoint.limit, endpoint.limit_key.as_deref()), (DEFAULT_MOST, None));
            let wire = wire::named(api).unwrap();
            let request = wire.request(&endpoint, wire::Prompt::plain("", &[], &[]));
            assert_eq!(request.body[key], 8192, "{api}");
            // The other API's key is not sent too.
            assert_eq!(request.body["max_completion_tokens"], serde_json::Value::Null);
        }
    }

    #[test]
    fn a_key_of_another_api_is_refused_and_the_right_one_named() {
        let problems = Endpoint::read("local", &file("responses", "- max_tokens: 300\n")).unwrap_err();
        assert_eq!(problems, ["local: `max_tokens` is the answer limit of another API; `responses` takes `max_output_tokens`"]);
        let problems = Endpoint::read("local", &file("messages", "- max_completion_tokens: 300\n")).unwrap_err();
        assert_eq!(problems, ["local: `max_completion_tokens` is the answer limit of another API; `messages` takes `max_tokens`"]);
        let problems = Endpoint::read("local", &file("chat", "- max_output_tokens: 300\n")).unwrap_err();
        assert!(problems[0].contains("`chat` takes `max_tokens` or `max_completion_tokens`"), "{problems:?}");
    }

    #[test]
    fn most_is_refused_and_says_which_key_to_use() {
        let problems = Endpoint::read("local", &file("responses", "- most: 300\n")).unwrap_err();
        assert_eq!(problems, ["local, line 7: `most` is not a key any more: write the answer limit with `max_output_tokens`"]);
        let problems = Endpoint::read("local", &file("chat", "- most: 300\n")).unwrap_err();
        assert!(problems[0].contains("`max_tokens` or `max_completion_tokens`"), "{problems:?}");
    }

    #[test]
    fn a_limit_line_may_come_before_api() {
        let text = "The model here.\n\n## endpoint\n- max_output_tokens: 700\n- address: http://127.0.0.1:8873/v1\n- model: small\n- api: responses\n";
        let endpoint = Endpoint::read("local", text).unwrap();
        assert_eq!((endpoint.limit, endpoint.limit_key.as_deref()), (700, Some("max_output_tokens")));
        // The same lines for another API are refused, whichever line comes first.
        let wrong = text.replace("api: responses", "api: messages");
        assert!(Endpoint::read("local", &wrong).unwrap_err()[0].contains("another API"));
        // And `most` before `api` is told the key of the api that comes after.
        let most = text.replace("max_output_tokens", "most");
        assert!(Endpoint::read("local", &most).unwrap_err()[0].contains("`max_output_tokens`"));
    }

    #[test]
    fn two_limit_lines_are_refused() {
        let problems = Endpoint::read("local", &file("chat", "- max_tokens: 300\n- max_completion_tokens: 400\n")).unwrap_err();
        assert_eq!(problems, ["local, line 8: the answer limit is written once (it is already on line 7)"]);
    }

    #[test]
    fn a_wrong_key_is_never_skipped_so_a_misspelt_limit_cannot_fall_back_to_the_default() {
        let problems = Endpoint::read("local", &file("chat", "- max_token: 300\n")).unwrap_err();
        assert!(problems[0].contains("`max_token` is not something"), "{problems:?}");
    }

    #[test]
    fn every_mistake_is_listed_at_once_with_the_lines_that_have_one() {
        let problems = Endpoint::read("odd", "Odd.\n\n## endpoint\n- api: responses\n- key: sk-abc\n- max_tokens: 5\n- holds: 4\n").unwrap_err();
        assert_eq!(problems.len(), 5, "{problems:?}");
        assert!(problems[0].starts_with("odd, line 5: `key`"));
        assert!(problems.iter().all(|problem| !problem.contains("sk-abc")), "a pasted key is never echoed: {problems:?}");
    }

    #[test]
    fn validate_checks_a_finished_endpoint() {
        let mut endpoint = Endpoint::read("local", LOCAL).unwrap();
        assert_eq!(endpoint.validate(), Ok(()));
        endpoint.api = "responses".to_string();
        assert!(endpoint.validate().unwrap_err()[0].contains("`max_output_tokens`"));
        endpoint.limit_key = None;
        endpoint.address = "ftp://x".to_string();
        assert_eq!(endpoint.validate().unwrap_err(), ["local: `address` starts with http:// or https://"]);
    }

    #[test]
    fn a_run_kept_before_the_key_was_written_still_reads_and_sends_the_default_key() {
        let kept = r#"{"name":"local","about":"Here.","api":"responses","address":"http://127.0.0.1:1/v1","model":"small","key_from":null,"most":256,"holds":null}"#;
        let endpoint: Endpoint = serde_json::from_str(kept).unwrap();
        assert_eq!((endpoint.limit, endpoint.limit_key.clone()), (256, None));
        let request = wire::named("responses").unwrap().request(&endpoint, wire::Prompt::plain("", &[], &[]));
        assert_eq!(request.body["max_output_tokens"], 256);
        // Kept again, it is written with the new names and reads back the same.
        assert_eq!(serde_json::from_str::<Endpoint>(&serde_json::to_string(&endpoint).unwrap()).unwrap(), endpoint);
    }

    #[test]
    fn speaking_another_api_keeps_the_number_and_takes_a_key_that_api_accepts() {
        let endpoint = Endpoint::read("local", &file("chat", "- max_completion_tokens: 300\n")).unwrap();
        let responses = endpoint.clone().speaking("responses").unwrap();
        assert_eq!((responses.limit, responses.limit_key.as_deref()), (300, Some("max_output_tokens")));
        assert_eq!(responses.validate(), Ok(()));
        // A key the new API takes stays.
        let chat = Endpoint::read("local", LOCAL).unwrap().speaking("messages").unwrap();
        assert_eq!(chat.limit_key.as_deref(), Some("max_tokens"));
        // No key written: none is added.
        assert_eq!(Endpoint::read("local", &file("chat", "")).unwrap().speaking("responses").unwrap().limit_key, None);
    }
}
