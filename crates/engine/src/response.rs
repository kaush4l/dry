//! response.rs: what an answer must hold, read from `responses/{name}.md`, and the answer read back.
//! The whole file is its keys: `- key: description`, one a line, in order.

use std::borrow::Cow;

use serde::{Deserialize, Deserializer, Serialize};

use crate::format::{Format, Values, markup};
use crate::record::Record;
use crate::store::Kind;
use crate::Error;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResponseSpec {
    pub name: String,
    /// Each key and its description, in order.
    #[serde(deserialize_with = "keys")]
    pub keys: Vec<(String, String)>,
}

impl Record for ResponseSpec {
    const KIND: Kind = Kind::many("responses").with_text("keys");
}

impl ResponseSpec {
    pub fn key_names(&self) -> Vec<String> {
        self.keys.iter().map(|(key, _)| key.clone()).collect()
    }

    pub fn instructions(&self, format: &dyn Format) -> String {
        format.instructions(&self.keys)
    }

    /// The answer, or a parse error and nothing more: asking again is the engine's flow.
    pub fn parse(&self, format: &dyn Format, words: &str) -> Result<Answer, Error> {
        let words = markup::rewritten(words);
        match format.parse(&self.key_names(), &words) {
            Ok(values) => Ok(Answer { values: values.into_iter().map(|(key, given)| (key, unmarked(format, given))).collect() }),
            Err(problem) => self.own_calls(format, &words).or_else(|| self.of_markup(&words)).ok_or(problem),
        }
    }

    /// An answer that left the format for the tool calls its model was trained on: what it said
    /// before the first is its first key's (think), the calls are `act`'s. None when it holds none.
    ///
    /// ```text
    /// First the pages.<|start|>assistant to=app.list<|message|>page   →   think [First the pages.]
    ///                                                                     act [app.list(page)]
    /// ```
    fn own_calls(&self, format: &dyn Format, words: &str) -> Option<Answer> {
        let (before, calls) = words.split_once(OWN_CALL)?;
        // It may come back to the format inside a call it had begun: then that is its answer.
        let whole = calls.split(OWN_CALL).filter_map(|call| call.split_once(MESSAGE)).find_map(|(_, given)| format.parse(&self.key_names(), given).ok());
        if let Some(values) = whole {
            return Some(Answer { values });
        }
        let calls: Vec<String> = calls.split(OWN_CALL).flat_map(own_calls).collect();
        if calls.is_empty() {
            return None;
        }
        Some(self.of(before, &unmarked(format, calls)))
    }

    /// An answer of only markup, or of words and then markup (`format/markup.rs`), with no `act [`.
    fn of_markup(&self, words: &str) -> Option<Answer> {
        if words.lines().any(|line| line.trim_start().starts_with("act [")) {
            return None;
        }
        markup::alone(words).map(|(before, calls)| self.of(before, &calls))
    }

    /// The answer that says `before` under its first key, and makes these calls.
    fn of(&self, before: &str, calls: &[String]) -> Answer {
        let value = |key: &String| match key.as_str() {
            "act" => calls.to_vec(),
            _ if *key == self.keys[0].0 => vec![before.trim().replace('"', "'")],
            _ => Vec::new(),
        };
        Answer { values: self.key_names().into_iter().map(|key| (key.clone(), value(&key))).collect() }
    }
}

/// These values, with a call of the model's own markup in ours where one was written in quotes, or
/// as the input of a call of its own way: it is only seen once those are off.
fn unmarked(format: &dyn Format, given: Vec<String>) -> Vec<String> {
    let mut values = Vec::new();
    for value in given {
        match markup::rewritten(&value) {
            Cow::Borrowed(_) => values.push(value),
            Cow::Owned(calls) => match format.parse(&["act".to_string()], &format!("act [{calls}]")) {
                Ok(read) => values.extend(read.into_iter().flat_map(|(_, calls)| calls)),
                Err(_) => values.push(value),
            },
        }
    }
    values
}

/// What comes before a call's name where a model writes calls its own way.
const OWN_CALL: &str = "<|start|>assistant to=";
/// What comes before its input.
const MESSAGE: &str = "<|message|>";

/// The calls after one of the model's own marks: one, or several of that tool with a `;` between them.
fn own_calls(written: &str) -> Vec<String> {
    let Some(call) = own_call(written) else { return Vec::new() };
    let Some((name, given)) = crate::tool::split_call(&call).filter(|(_, given)| given.contains(");") && !given.contains("<<<")) else { return vec![call] };
    let each: Option<Vec<String>> = given.trim().trim_end_matches(';').split_inclusive(");").map(|one| {
        let one = one.trim().trim_end_matches(';').trim_end();
        let one = if one.starts_with('.') { format!("{name}{one}") } else { one.to_string() };
        crate::tool::split_call(&one).filter(|(path, _)| path.starts_with(&format!("{name}."))).map(|_| one)
    }).collect();
    each.unwrap_or(vec![call])
}

/// `app.list<|message|>page` → `app.list(page)`, `files<|message|>.open(a)` → `files.open(a)`; one written with its
/// brackets stays as it is.
fn own_call(written: &str) -> Option<String> {
    let (to, given) = written.split_once(MESSAGE).unwrap_or((written, ""));
    let to = to.split("<|").next()?.trim();
    if to.ends_with(')') {
        return Some(to.to_string());
    }
    let name = to.split_whitespace().next()?;
    let given = given[..own_mark(given).unwrap_or(given.len())].trim();
    // The rest of its name stands in the input.
    let is_call = |rest: &str| crate::tool::split_call(rest).is_some_and(|(path, _)| !path.starts_with('.')) && !rest.contains(");");
    if given.strip_prefix('.').is_some_and(is_call) {
        return Some(format!("{name}{given}"));
    }
    // No input is written `[]` or `{}` there.
    let given = if ["[]", "{}"].contains(&given) { "" } else { given };
    // Written with our own marks inside its own: `[terminal.run(ls)]`, `(ls)`.
    let whole = given.strip_prefix('[').and_then(|call| call.strip_suffix(']')).filter(|call| call.starts_with(&format!("{name}(")) && call.ends_with(')'));
    if let Some(call) = whole {
        return Some(call.to_string());
    }
    let given = given.strip_prefix('(').and_then(|input| input.strip_suffix(')')).filter(|input| !input.contains(['(', ')'])).unwrap_or(given);
    Some(format!("{name}({})", only_parameters(name, given).unwrap_or_else(|| given.to_string())))
}

/// `<x:parameter name="name">skeleton</x:parameter>`, with no call written around it: the text of the only
/// one, whatever it is called there; of several, the call around them that was left out.
fn only_parameters(name: &str, given: &str) -> Option<String> {
    let (space, rest) = given.strip_prefix('<')?.split_once(":parameter name=\"")?;
    let end = format!("</{space}:parameter>");
    if space.contains(['<', '>', ' ']) || !given.ends_with(&end) {
        return None;
    }
    if given.matches(&end).count() == 1 {
        return rest.split_once("\">").map(|(_, text)| text[..text.len() - end.len()].to_string());
    }
    Some(format!("<{space}:function_calls>\n<{space}:invoke name=\"{name}\">\n{given}\n</{space}:invoke>\n</{space}:function_calls>"))
}

/// Where the first of the model's own marks is, `<|end|>`. A program may have a `<|` that is none.
fn own_mark(text: &str) -> Option<usize> {
    let is_mark = |at: &usize| text[at + 2..].split_once("|>").is_some_and(|(word, _)| !word.is_empty() && word.chars().all(|c| c.is_ascii_alphabetic()));
    text.match_indices("<|").map(|(at, _)| at).find(is_mark)
}

/// The keys as the file writes them, or as a record read before gives them back.
fn keys<'de, D: Deserializer<'de>>(given: D) -> Result<Vec<(String, String)>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Written {
        Lines(String),
        Read(Vec<(String, String)>),
    }
    let text = match Written::deserialize(given)? {
        Written::Read(keys) => return Ok(keys),
        Written::Lines(text) => text,
    };
    let mut keys = Vec::new();
    for (number, line) in text.lines().enumerate().map(|(n, line)| (n + 1, line.trim())) {
        if line.is_empty() {
            continue;
        }
        let pair = line.strip_prefix("- ").and_then(|rest| rest.split_once(": "));
        match pair {
            Some((key, about)) if !key.is_empty() && key.chars().all(|c| c.is_alphanumeric() || c == '_') => keys.push((key.to_string(), about.to_string())),
            _ => return Err(serde::de::Error::custom(format!("line {number}: expected '- key: description', found {line:?}"))),
        }
    }
    if keys.is_empty() {
        return Err(serde::de::Error::custom("no keys"));
    }
    Ok(keys)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Answer {
    pub values: Values,
}

impl Answer {
    pub fn get(&self, key: &str) -> &[String] {
        self.values.iter().find(|(name, _)| name == key).map(|(_, values)| values.as_slice()).unwrap_or_default()
    }

    /// Back to text in the format, for the history. `parse` reads it again.
    pub fn write(&self, format: &dyn Format) -> String {
        format.write(&self.values)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::toon::Toon;

    #[test]
    fn calls_written_the_models_own_way_are_read_and_plain_words_still_are_not() {
        let spec = ResponseSpec { name: "React".into(), keys: vec![("think".into(), "why".into()), ("act".into(), "calls".into())] };
        let read = |words: &str| spec.parse(&Toon, words).map(|answer| answer.write(&Toon));
        assert_eq!(read("First the pages.<|start|>assistant to=app.list<|message|>page").unwrap(), "think [First the pages.]\nact [app.list(page)]");
        let two = "Look.<|start|>assistant to=theme.list<|message|>[]<|start|>assistant to=app.list(theme)";
        assert_eq!(read(two).unwrap(), "think [Look.]\nact [theme.list(), app.list(theme)]");
        let back = "Plan.<|start|>assistant to=plan.add<|message|>think [Set it up]\nact [plan.add(build, a), plan.add(check, b)]<|end|>";
        assert_eq!(read(back).unwrap(), "think [Set it up]\nact [plan.add(build, a), plan.add(check, b)]");
        assert_eq!(read("Go.<|start|>assistant to=terminal.run<|message|>f <| g |> h<|call|>").unwrap(), "think [Go.]\nact [terminal.run(f <| g |> h)]");
        assert!(read("I will look at the pages.").is_err());
        let both = "Go.<|start|>assistant to=skills.open<|message|><x:function_calls>\n<x:invoke name=\"skills.open\">\n<x:parameter name=\"name\">skeleton</x:parameter>\n</x:invoke>\n</x:function_calls>";
        assert_eq!(read(both).unwrap(), "think [Go.]\nact [skills.open(name: skeleton)]");
        let bare = |given: &str| read(&format!("Go.<|start|>assistant to=files.write<|message|>{given}")).unwrap();
        assert_eq!(bare("<x:parameter name=\"open\">skeleton</x:parameter>"), "think [Go.]\nact [files.write(skeleton)]");
        assert_eq!(bare("<x:parameter name=\"path\">a.py</x:parameter>\n<x:parameter name=\"text\">one</x:parameter>"), "think [Go.]\nact [files.write(path: a.py, text: one)]");
        assert_eq!(bare("[files.write(a.py, one)]"), "think [Go.]\nact [files.write(a.py, one)]");
        assert_eq!(bare("(a.py, one)"), "think [Go.]\nact [files.write(a.py, one)]");
        assert_eq!(bare("(a) and (b)"), "think [Go.]\nact [files.write((a) and (b))]");
        // The rest of the name in the input, and several calls in one.
        assert_eq!(read("Go.<|start|>assistant to=files<|message|>.open(path=\"a.md\")").unwrap(), "think [Go.]\nact [files.open(path=\"a.md\")]");
        for each in ["files.open(\"a.py\"); files.open(\"b.py\")", ".open(\"a.py\"); .open(\"b.py\");"] {
            let calls = spec.parse(&Toon, &format!("Go.<|start|>assistant to=files<|message|>{each}")).unwrap().get("act").to_vec();
            assert_eq!(calls, ["files.open(\"a.py\")", "files.open(\"b.py\")"], "{each}");
        }
        assert_eq!(read("Go.<|start|>assistant to=terminal.run<|message|>(cd a); (ls)").unwrap(), "think [Go.]\nact [terminal.run((cd a); (ls))]");
        let quoted = r#"act ["skills.open(<x:function_calls>\n<x:invoke name=\"skills.open\">\n<x:parameter name=\"name\">skeleton</x:parameter>\n</x:invoke>\n</x:function_calls>)", reply(ok)]"#;
        assert_eq!(read(&format!("think [Go]\n{quoted}")).unwrap(), "think [Go]\nact [skills.open(name: skeleton), reply(ok)]");
    }
}
