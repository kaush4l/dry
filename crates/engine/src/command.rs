//! command.rs: a command line as far as its words say what it does: whether it only shows what stands in files.

/// The call that runs a command.
pub const RUN: &str = "terminal.run";

/// Whether a path is this file, or one of this name in some folder.
pub fn is_named(path: &str, file: &str) -> bool {
    path.strip_suffix(file).is_some_and(|before| before.is_empty() || before.ends_with('/'))
}

/// Whether this command only shows what stands in files.
pub fn only_reads(command: &str) -> bool {
    let reads = |words: &[String]| match words.first().map_or("", |word| name(word)) {
        "cd" | "cat" | "head" | "tail" | "nl" | "less" | "more" | "bat" => written(words).is_empty(),
        "sed" => words.get(1).is_some_and(|word| word == "-n"),
        _ => false,
    };
    let pieces = pieces(command);
    !pieces.is_empty() && pieces.iter().all(|piece| reads(&words(piece)))
}

/// `/usr/bin/python3` is `python3`.
fn name(word: &str) -> &str {
    word.rsplit('/').next().unwrap_or(word)
}

/// The files this command writes, as far as its words say so.
fn written(words: &[String]) -> Vec<String> {
    let mut found = Vec::new();
    for (at, word) in words.iter().enumerate() {
        let into = word.trim_start_matches(|letter: char| letter.is_ascii_digit()).strip_prefix('>').map(|rest| rest.trim_start_matches('>'));
        match into {
            Some("") => found.extend(words.get(at + 1).cloned()),
            Some(into) if !into.starts_with('&') => found.push(into.to_string()),
            _ => {}
        }
    }
    let first = words.first().map_or("", |word| name(word));
    let is_in_place = first == "sed" && words.iter().any(|word| word.starts_with("-i"));
    if is_in_place || ["tee", "cp", "mv", "rm"].contains(&first) {
        found.extend(words[1..].iter().filter(|word| !word.starts_with('-') && !word.contains([' ', '>'])).cloned());
    }
    found.retain(|path| !path.starts_with("/dev/") && !path.starts_with("/tmp/"));
    found.into_iter().map(|path| path.trim_start_matches("./").to_string()).collect()
}

/// The commands of a line, or of several, without the texts that are given to them (`<<EOF`).
fn pieces(line: &str) -> Vec<String> {
    let (mut found, mut now, mut quote, mut deep) = (Vec::new(), String::new(), None, 0usize);
    let mut text_ends: Option<String> = None;
    let letters: Vec<char> = line.chars().collect();
    let mut at = 0;
    while at < letters.len() {
        let (letter, next) = (letters[at], letters.get(at + 1).copied());
        let mut long = None;
        match letter {
            '\\' if quote != Some('\'') => {
                now.extend([Some(letter), next].into_iter().flatten());
                at += 2;
                continue;
            }
            _ if quote.is_some() => quote = quote.filter(|quote| *quote != letter),
            '\'' | '"' => quote = Some(letter),
            '(' => deep += 1,
            ')' => deep = deep.saturating_sub(1),
            '<' if next == Some('<') && letters.get(at + 2) != Some(&'<') => {
                let rest: String = letters[at + 2..].iter().collect();
                let word = rest.trim_start_matches(['-', '~', ' ']).split_whitespace().next().unwrap_or_default();
                text_ends = Some(word.trim_matches(['\'', '"']).to_string());
            }
            '\n' => {
                if let Some(end) = text_ends.take() {
                    let rest: String = letters[at + 1..].iter().collect();
                    at += rest.split_inclusive('\n').take_while(|line| line.trim() != end).chain([end.as_str()]).map(|line| line.chars().count()).sum::<usize>();
                }
                long = Some(1);
            }
            _ if deep > 0 => {}
            '&' if next == Some('&') => long = Some(2),
            '|' if next == Some('|') => long = Some(2),
            // (`2>&1` and `&> file` are where it writes to.)
            '&' if now.ends_with('>') || next == Some('>') => {}
            ';' | '|' | '&' => long = Some(1),
            _ => {}
        }
        match long {
            Some(long) => {
                found.push(std::mem::take(&mut now));
                at += long;
            }
            None => {
                now.push(letter);
                at += 1;
            }
        }
    }
    found.push(now);
    found.iter().map(|piece| piece.trim().to_string()).filter(|piece| !piece.is_empty() && !piece.starts_with('#')).collect()
}

/// The words of a command, each without its quotes.
fn words(command: &str) -> Vec<String> {
    let (mut found, mut now, mut quote, mut is_word) = (Vec::new(), String::new(), None, false);
    for letter in command.chars() {
        match letter {
            _ if quote == Some(letter) => quote = None,
            _ if quote.is_some() => now.push(letter),
            '\'' | '"' => (quote, is_word) = (Some(letter), true),
            _ if letter.is_whitespace() => {
                if is_word {
                    found.push(std::mem::take(&mut now));
                }
                is_word = false;
            }
            _ => {
                now.push(letter);
                is_word = true;
            }
        }
    }
    if is_word {
        found.push(now);
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_read_command_by_command_without_the_texts_in_it() {
        assert_eq!(pieces("cd a && bun test 2>&1 | tail -5; ls"), ["cd a", "bun test 2>&1", "tail -5", "ls"]);
        assert_eq!(pieces("echo 'a; b | c' || true;"), ["echo 'a; b | c'", "true"]);
        assert_eq!(pieces("cat > t.py <<'EOF'\nbun test\nEOF\npython3 t.py\n# done"), ["cat > t.py <<'EOF'", "python3 t.py"]);
        assert_eq!(pieces("echo $(date; pwd)"), ["echo $(date; pwd)"]);
    }

    #[test]
    fn a_command_that_writes_or_runs_anything_does_not_only_read() {
        for reads in ["cat a.py", "cd shop && sed -n 1,20p a.py", "/bin/cat a.py | head -5"] {
            assert!(only_reads(reads), "{reads}");
        }
        for does in ["cat a.py > b.py", "sed -i s/a/b/ a.py", "cat a.py; python3 a.py", "ls", ""] {
            assert!(!only_reads(does), "{does}");
        }
    }
}
