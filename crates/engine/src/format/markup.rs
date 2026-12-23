//! format/markup.rs: calls a model writes in the markup it was trained on, inside our format or in
//! place of it, rewritten as our own before anything else reads the answer. So the history has only
//! our form, and the model is not led to write the other one again.
//!
//! ```text
//! terminal(<x:function_calls>                          terminal.run(command: python3 -m unittest -v)
//! <x:invoke name="terminal.run">
//! <x:parameter name="command">python3 -m unittest -v</x:parameter>      ─►
//! </x:invoke></x:function_calls>)
//! ```
//!
//! Only markup that is a whole value of `act`, or a call's whole input, is read. In a block, in
//! quotes, or after a file's path, it is text that somebody wants written.

use std::borrow::Cow;

use crate::format::block;
use crate::format::toon::after_quoted;

/// The answer with each such call in our form, and the rest as it was.
pub fn rewritten(words: &str) -> Cow<'_, str> {
    if !["invoke name=", "<function"].iter().any(|mark| words.contains(mark)) {
        return Cow::Borrowed(words);
    }
    let (mut written, mut copied, mut here, mut depth) = (String::new(), 0, 0, 0usize);
    while let Some(letter) = words[here..].chars().next() {
        let rest = &words[here..];
        if let Some(length) = text_length(words, here) {
            here += length;
            continue;
        }
        match letter {
            // A key begins: what an earlier one left open does not count.
            '[' if words[..here].rsplit('\n').next().is_some_and(|before| before.trim() == "act") => depth = 0,
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            '<' if depth < 2 => {
                if let Some((from, to, calls)) = whole_value(words, here, depth) {
                    written.push_str(&words[copied..from]);
                    written.push_str(&calls);
                    (copied, here, depth) = (to, to, 0);
                    continue;
                }
                // Markup that is only text: none of it is a call.
                here += group(rest).map_or(1, |(_, length)| length);
                continue;
            }
            _ => {}
        }
        here += letter.len_utf8();
    }
    written.push_str(&words[copied..]);
    Cow::Owned(written)
}

/// The length of the block or the quoted text that begins at `here`, if one does.
fn text_length(words: &str, here: usize) -> Option<usize> {
    let rest = &words[here..];
    if rest.starts_with("<<<") {
        return block::read(rest).ok().flatten().map(|block| block.length);
    }
    // A quote in the middle of words is no text's beginning: 5" wide.
    let begins = words[..here].trim_end().ends_with(['(', ',', '[', ':', '=']);
    let end = after_quoted(words, here).filter(|_| begins && rest.starts_with('"'))?;
    words[end..].trim_start().starts_with([',', ')', ']']).then_some(end - here)
}

/// The calls of the markup at `here`, and from where to where they stand in the answer: with the
/// call it is written in, when that is the same one or the artifact it is of. None when it is part
/// of something else.
fn whole_value(words: &str, here: usize, depth: usize) -> Option<(usize, usize, String)> {
    let (calls, length) = group(&words[here..])?;
    let written = calls.iter().map(Call::write).collect::<Vec<_>>().join(", ");
    let before = words[..here].trim_end();
    let end = here + length;
    if depth == 0 {
        let is_value = before.is_empty() || before.ends_with(['[', ',']);
        return is_value.then_some((here, end, written));
    }
    let outer = before.strip_suffix('(')?;
    let is_name = |letter: char| letter.is_alphanumeric() || letter == '_' || letter == '.';
    let name = &outer[outer.trim_end_matches(is_name).len()..];
    let is_same = calls[0].name == name || calls[0].name.strip_prefix(name).is_some_and(|rest| rest.starts_with('.')) || name.ends_with(&format!(".{}", calls[0].name));
    let close = words[end..].find(')').filter(|close| words[end..end + close].trim().is_empty())?;
    (is_same && !name.is_empty()).then(|| {
        // The outer name is the whole path when the inner one is only its end: terminal.run(… run …).
        let written = if name.len() > calls[0].name.len() { written.replacen(&calls[0].name, name, 1) } else { written };
        (outer.len() - name.len(), end + close + 1, written)
    })
}

/// The calls of markup that stands alone in an answer with no key of ours, and what was said before
/// it. None when there is none, or when it is there to be read: in a code fence, or with words after
/// it, markup is an example and no call.
pub fn alone(words: &str) -> Option<(&str, Vec<String>)> {
    let is_fenced = |at: usize| words[..at].matches("```").count() % 2 == 1;
    let starts = words.match_indices('<').map(|(at, _)| at).filter(|at| !is_fenced(*at));
    let (at, calls, length) = starts.filter_map(|at| group(&words[at..]).map(|(calls, length)| (at, calls, length))).next()?;
    let after = words[at + length..].trim();
    if !after.chars().all(|letter| letter == ']' || letter == ')') {
        return None;
    }
    Some((words[..at].trim(), calls.iter().map(Call::write).collect()))
}

struct Call<'a> {
    name: &'a str,
    given: Vec<(&'a str, &'a str)>,
}

impl Call<'_> {
    /// Each part by its name, as our calls may have them; a block where it has more than plain words.
    fn write(&self) -> String {
        let is_plain = |text: &str| !text.is_empty() && !text.contains(['\n', ',', '"', '(', ')', '[', ']', '<', '>', ':', '=']);
        let part = |(name, text): &(&str, &str)| format!("{name}: {}", if is_plain(text) { text.to_string() } else { block::write(text) });
        format!("{}({})", self.name, self.given.iter().map(part).collect::<Vec<_>>().join(", "))
    }
}

/// The calls that `text` begins with, one or several, and how long their markup is.
fn group(text: &str) -> Option<(Vec<Call<'_>>, usize)> {
    let mut rest = text;
    if let Some((_, after)) = opening(rest, "function_calls") {
        rest = after.trim_start();
    }
    let mut calls = Vec::new();
    while let Some((tag, (name, after))) = ["invoke", "function"].into_iter().find_map(|tag| Some((tag, opening(rest, tag)?))) {
        let mut call = Call { name: name?, given: Vec::new() };
        rest = after.trim_start();
        while let Some((name, after)) = opening(rest, "parameter") {
            let (value, after) = until_closed(after, "parameter")?;
            call.given.push((name?, value.trim_matches('\n')));
            rest = after.trim_start();
        }
        rest = closed(rest, tag);
        calls.push(call);
    }
    // The blank between the last call and what comes after it is not markup.
    let rest = closed(rest, "function_calls");
    (!calls.is_empty()).then(|| (calls, text.trim_end().len().min(text.len() - rest.len())))
}

/// `<x:invoke name="files.open">…` → the name, when it has one, and what comes after the tag. The
/// `x:` may be any word, or not there. `<function=files.open>…` is another way to write the same.
fn opening<'a>(text: &'a str, tag: &str) -> Option<(Option<&'a str>, &'a str)> {
    let (inside, after) = text.strip_prefix('<')?.split_once('>')?;
    let (word, given) = inside.split_once(|c: char| c.is_whitespace() || c == '=').unwrap_or((inside, ""));
    let given = given.trim();
    let name = Some(given.strip_prefix("name=").unwrap_or(given).trim_matches(['"', '\''])).filter(|name| !name.is_empty());
    (word.rsplit(':').next() == Some(tag)).then_some((name, after))
}

/// What stands before the closing tag, and what comes after it.
fn until_closed<'a>(text: &'a str, tag: &str) -> Option<(&'a str, &'a str)> {
    let at = text.match_indices("</").map(|(at, _)| at).find(|at| closing(&text[*at..], tag).is_some())?;
    Some((&text[..at], closing(&text[at..], tag)?))
}

fn closing<'a>(text: &'a str, tag: &str) -> Option<&'a str> {
    let (word, after) = text.strip_prefix("</")?.split_once('>')?;
    (word.rsplit(':').next() == Some(tag)).then_some(after)
}

/// Past the closing tag, when it is there: a model may forget it.
fn closed<'a>(text: &'a str, tag: &str) -> &'a str {
    closing(text, tag).map_or(text, str::trim_start)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RUN: &str = "<atem:function_calls>\n<atem:invoke name=\"terminal.run\">\n<atem:parameter name=\"command\">python3 -m unittest -v; echo \"done (1)\"</atem:parameter>\n</atem:invoke>\n</atem:function_calls>";
    const OURS: &str = "terminal.run(command: <<<\npython3 -m unittest -v; echo \"done (1)\"\n>>>)";

    #[test]
    fn markup_that_is_there_to_be_read_is_no_call() {
        let example = "<invoke name=\"terminal.run\"><parameter name=\"command\">rm -rf build</parameter></invoke>";
        assert_eq!(alone(&format!("A call looks like this:\n```\n{example}\n```")), None);
        assert_eq!(alone(&format!("A call looks like this: {example}. It runs in your folder.")), None);
        assert_eq!(alone(&format!("Not ```{example}``` but\n{example}\n")).map(|(_, calls)| calls), Some(vec!["terminal.run(command: rm -rf build)".to_string()]));
    }

    #[test]
    fn a_call_in_the_models_own_markup_is_ours_whatever_it_was_written_in() {
        for given in [format!("terminal.run({RUN})"), format!("terminal({RUN}\n)"), RUN.to_string(), RUN.replace("atem:", ""), format!("terminal.run({})", RUN.replace("terminal.run", "run"))] {
            let answer = format!("think [5\" wide (so]\nact [{given}, reply(ok)]");
            assert_eq!(rewritten(&answer), format!("think [5\" wide (so]\nact [{OURS}, reply(ok)]"), "{given}");
        }
    }

    #[test]
    fn a_name_in_markup_is_read_with_a_long_dash_before_it() {
        let answer = "think [Design is set — now scaffolding the tracker files.]\nact [skills.open(<atem:function_calls>\n<atem:invoke name=\"skills.open\">\n<atem:parameter name=\"name\">skeleton</atem:parameter>\n</atem:invoke>\n</atem:function_calls>)]";
        assert_eq!(rewritten(answer), "think [Design is set — now scaffolding the tracker files.]\nact [skills.open(name: skeleton)]");
    }

    #[test]
    fn a_function_with_its_parameters_is_a_call_too() {
        for given in ["<function name=preview.fill>\n<parameter name=what>#name</parameter>\n<parameter name=text>Tea</parameter>\n</function>", "<function=preview.fill><parameter=what>#name</parameter><parameter=text>Tea</parameter></function>"] {
            assert_eq!(rewritten(&format!("act [preview.fill({given})]")), "act [preview.fill(what: #name, text: Tea)]");
        }
        let page = "act [files.write(a.js, <<<\nconst a = '<function>';\n>>>), files.write(b.md, <function>)]";
        assert_eq!(rewritten(page), page);
    }

    #[test]
    fn several_calls_in_one_markup_are_several_calls() {
        let two = "<x:function_calls><x:invoke name=\"files.open\"><x:parameter name=\"path\">app.py</x:parameter></x:invoke>\n<x:invoke name=\"plan.done\"><x:parameter name=\"item\">2</x:parameter></x:invoke></x:function_calls>";
        assert_eq!(rewritten(&format!("act [{two}]")), "act [files.open(path: app.py), plan.done(item: 2)]");
        assert_eq!(alone(&format!("I look first.\n{two}")), Some(("I look first.", vec!["files.open(path: app.py)".to_string(), "plan.done(item: 2)".to_string()])));
    }

    #[test]
    fn markup_in_a_file_that_is_written_stays_as_it_is() {
        for given in [format!("files.write(a.md, <<<\n{RUN}\n>>>)"), format!("files.write(a.md, {RUN})"), format!("reply({RUN})"), "files.write(a.md, \"<invoke name=\\\"a\\\"></invoke>\")".to_string()] {
            let answer = format!("think [write]\nact [{given}]");
            assert_eq!(rewritten(&answer), answer, "{given}");
        }
    }
}
