//! A diff: what changed between two texts, line by line.
//!
//! ```text
//!     one            kept
//!   - two            removed
//!   + 2              added
//!     three          kept
//!   … 40 lines the same
//! ```
//!
//! Which lines two texts share is found by the `similar` crate, which the
//! app already carries. A version of our own would be a table of every line
//! against every line: short to write, but 25 million places for two files
//! of 5,000 lines. This file only chooses what is shown, and in which words.

use similar::{ChangeTag, DiffOp, TextDiff};

/// How many lines that did not change are shown on each side of one that did.
const AROUND: usize = 3;

/// The most lines either text may have. The work grows with the lines times
/// the changes, and a window waits for it.
const MOST_LINES: usize = 5_000;

/// What changed between two texts.
#[derive(Clone, Debug, PartialEq)]
pub struct Diff {
    /// How many lines were added, and how many removed.
    pub added: usize,
    pub removed: usize,
    /// The changed lines and those around them, in order.
    pub lines: Vec<Line>,
}

/// One line of a diff.
#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    /// In both texts.
    Kept(String),
    /// Only in the text after.
    Added(String),
    /// Only in the text before.
    Removed(String),
    /// This many lines, the same in both, left out here.
    Same(usize),
}

impl Line {
    /// The line as shown: its mark, then its words.
    fn shown(&self) -> String {
        match self {
            Line::Kept(words) => format!("  {words}"),
            Line::Added(words) => format!("+ {words}"),
            Line::Removed(words) => format!("- {words}"),
            Line::Same(1) => "… 1 line the same".to_string(),
            Line::Same(lines) => format!("… {lines} lines the same"),
        }
    }
}

impl Diff {
    /// What changed from `before` to `after`, or why it is not worked out.
    pub fn between(before: &str, after: &str) -> Result<Diff, String> {
        if count_lines(before).max(count_lines(after)) > MOST_LINES {
            return Err(format!("It has more than {MOST_LINES} lines."));
        }
        let compared = TextDiff::from_lines(before, after);
        let name_breaks = breaks_differ(before, after);
        let mut diff = Diff { added: 0, removed: 0, lines: Vec::new() };
        // How far into the text before the lines shown so far reach.
        let mut reached = 0;
        // (`grouped_ops`: the changes, those near each other together, each
        // group with up to `AROUND` lines that did not change at its ends.)
        for group in compared.grouped_ops(AROUND) {
            let from = group.first().map_or(reached, |first| first.old_range().start);
            diff.leave_out(from - reached);
            for part in &group {
                diff.take(&compared, part, name_breaks);
                reached = part.old_range().end;
            }
        }
        if !diff.lines.is_empty() {
            diff.leave_out(compared.old_slices().len() - reached);
        }
        Ok(diff)
    }

    /// Say that this many lines, the same in both, are left out here.
    fn leave_out(&mut self, lines: usize) {
        if lines > 0 {
            self.lines.push(Line::Same(lines));
        }
    }

    /// Take in one part of the comparison: lines kept, added or removed.
    /// `name_breaks`: a changed line says when its line break is Windows'.
    fn take(&mut self, compared: &TextDiff<'_, '_, '_, str>, part: &DiffOp, name_breaks: bool) {
        for change in compared.iter_changes(part) {
            let mut words = change.value().trim_end_matches(['\n', '\r']).to_string();
            // Without these two, `- a` and `+ a` could show with nothing different.
            if name_breaks && change.value().ends_with("\r\n") && change.tag() != ChangeTag::Equal {
                words.push_str("  (Windows line break)");
            }
            if change.missing_newline() && change.tag() != ChangeTag::Equal {
                words.push_str("  (no line break at the end)");
            }
            match change.tag() {
                ChangeTag::Equal => self.lines.push(Line::Kept(words)),
                ChangeTag::Insert => {
                    self.added += 1;
                    self.lines.push(Line::Added(words));
                }
                ChangeTag::Delete => {
                    self.removed += 1;
                    self.lines.push(Line::Removed(words));
                }
            }
        }
    }

    /// How much changed, in words: `3 lines added, 1 removed`.
    pub fn counted(&self) -> String {
        let lines = |count: usize| if count == 1 { "1 line".to_string() } else { format!("{count} lines") };
        match (self.added, self.removed) {
            (0, 0) => "no lines changed".to_string(),
            (added, 0) => format!("{} added", lines(added)),
            (0, removed) => format!("{} removed", lines(removed)),
            (added, removed) => format!("{} added, {removed} removed", lines(added)),
        }
    }

    /// The lines as text, each with its mark: at most `most` of them, then
    /// a line that says how many more there are.
    pub fn text(&self, most: usize) -> String {
        let mut shown: Vec<String> = self.lines.iter().take(most).map(Line::shown).collect();
        if self.lines.len() > most {
            shown.push(format!("… {} more lines, not shown here", self.lines.len() - most));
        }
        shown.join("\n")
    }
}

/// How many lines a text has, counted as `similar` splits it: a line ends
/// at `\n`, `\r\n`, or a `\r` alone (which `str::lines` does not count).
fn count_lines(text: &str) -> usize {
    text.replace("\r\n", "\n").split_terminator(['\n', '\r']).count()
}

/// Whether the two texts together have both kinds of line break, Windows'
/// (`\r\n`) and the plain one (`\n`).
fn breaks_differ(before: &str, after: &str) -> bool {
    let windows = before.matches("\r\n").count() + after.matches("\r\n").count();
    let all = before.matches('\n').count() + after.matches('\n').count();
    windows > 0 && windows < all
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The lines `line 1` to `line <count>`.
    fn numbered(count: usize) -> String {
        (1..=count).map(|line| format!("line {line}\n")).collect()
    }

    #[test]
    fn a_changed_line_is_removed_and_added_with_the_lines_around_it() {
        let before = numbered(20);
        let diff = Diff::between(&before, &before.replace("line 10\n", "line ten\nand more\n")).unwrap();
        assert_eq!(diff.counted(), "2 lines added, 1 removed");
        assert_eq!(
            diff.text(100),
            "… 6 lines the same\n  line 7\n  line 8\n  line 9\n- line 10\n+ line ten\n+ and more\n  line 11\n  line 12\n  line 13\n… 7 lines the same"
        );
    }

    #[test]
    fn two_changes_far_apart_are_two_groups() {
        let before = numbered(40);
        let after = before.replace("line 5\n", "").replace("line 30\n", "");
        let diff = Diff::between(&before, &after).unwrap();
        assert_eq!(diff.counted(), "2 lines removed");
        assert_eq!(diff.lines.iter().filter(|line| matches!(line, Line::Same(_))).count(), 3);
        assert!(diff.lines.contains(&Line::Same(18)), "{:?}", diff.lines);
    }

    #[test]
    fn a_new_text_is_all_added_and_an_emptied_one_all_removed() {
        assert_eq!(Diff::between("", "a\n").unwrap().counted(), "1 line added");
        assert_eq!(Diff::between("a\nb\n", "").unwrap().text(9), "- a\n- b");
        assert_eq!(Diff::between("a\n", "a\n").unwrap(), Diff { added: 0, removed: 0, lines: Vec::new() });
    }

    #[test]
    fn a_line_break_missing_at_the_end_is_said() {
        assert_eq!(Diff::between("a\n", "a").unwrap().text(9), "- a\n+ a  (no line break at the end)");
    }

    /// A file saved with other line breaks would else show every line twice
    /// with nothing different to see.
    #[test]
    fn a_changed_kind_of_line_break_is_said() {
        assert_eq!(Diff::between("a\r\n", "a\n").unwrap().text(9), "- a  (Windows line break)\n+ a");
        assert_eq!(Diff::between("a\r\nb\r\n", "a\r\nc\r\n").unwrap().text(9), "  a\n- b\n+ c", "both have them: nothing to say");
    }

    /// A carriage return alone ends a line for the comparison too.
    #[test]
    fn lines_are_counted_as_they_are_compared() {
        assert!(Diff::between("", &"\r".repeat(MOST_LINES + 1)).is_err());
    }

    #[test]
    fn a_long_diff_is_cut_and_a_very_long_text_is_not_compared() {
        let diff = Diff::between("", &numbered(50)).unwrap();
        assert!(diff.text(10).ends_with("+ line 10\n… 40 more lines, not shown here"));
        assert_eq!(Diff::between("", &numbered(MOST_LINES + 1)).unwrap_err(), "It has more than 5000 lines.");
    }
}
