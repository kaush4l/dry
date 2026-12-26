//! files.rs: the files of a mission's folder, held against how it was before anybody worked in it, as git shows a change:
//! which are other, by how many lines, and who opened and wrote them. A press on one shows its lines.
//!
//! ```text
//!   {folder}.copies/0/before ─┐
//!   {folder} ─────────────────┴─► Folder ─► "3 of 7 changed  +46 -6", the tree, and one file's lines with their numbers
//! ```

use std::collections::BTreeMap;

use chat::mission::{Agent, Mission};
use dry_core::diff::{Diff, Line as Changed};
use dry_core::ui::word;

use super::log::{Touched, cut, touched};
use super::missions::{FILES, Line, Page};
use crate::tasks::some;

/// The most files that are listed: a folder may be a whole project.
const MOST: usize = 150;
/// The most changed lines that are drawn of one file.
const MOST_LINES: usize = 600;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum How {
    AsItWas,
    Changed,
    New,
    Gone,
    /// It is not known how it was: it was made before that was kept.
    NotKnown,
}

#[derive(Clone, Debug, PartialEq)]
pub struct File {
    pub path: String,
    pub how: How,
    pub added: usize,
    pub removed: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Folder {
    pub files: Vec<File>,
    /// How many files are in folders that tools make for themselves, and are not looked into.
    pub by_tools: usize,
}

impl File {
    /// By its text as it was and as it is; none where it is not there. (What is no text is only other, or not.)
    pub fn of(path: String, was: Option<&[u8]>, is: Option<&[u8]>) -> File {
        let text = |bytes: Option<&[u8]>| bytes.map_or(Some(String::new()), |bytes| String::from_utf8(bytes.to_vec()).ok());
        let how = match (was, is) {
            (None, _) => How::New,
            (_, None) => How::Gone,
            (Some(was), Some(is)) if was == is => How::AsItWas,
            _ => How::Changed,
        };
        let diff = (how != How::AsItWas).then(|| Diff::between(&text(was)?, &text(is)?).ok()).flatten();
        let (added, removed) = diff.map_or((0, 0), |diff| (diff.added, diff.removed));
        File { path, how, added, removed }
    }

    fn is_other(&self) -> bool {
        matches!(self.how, How::Changed | How::New | How::Gone)
    }
}

/// `+46 -6`
fn lines_of(added: usize, removed: usize) -> String {
    let one = |mark: &str, lines: usize| (lines > 0).then(|| format!("{mark}{lines}"));
    [one("+", added), one("-", removed)].into_iter().flatten().collect::<Vec<_>>().join(" ")
}

pub fn lines(page: &Page, mission: &Mission, agent: Option<&Agent>) -> Vec<Line> {
    let picked = page.opened.file.as_deref().unwrap_or_default();
    let touched = touched(page, mission, agent);
    if !picked.is_empty() && !picked.ends_with('/') {
        return of_one(page, mission, agent, picked, &touched);
    }
    let folder = page.around.folder(mission, agent);
    if folder.files.is_empty() && folder.by_tools == 0 {
        return vec![some([("quiet", Some(page.say(word::QUESTS_NO_FILE_YET)))])];
    }
    let other = folder.files.iter().filter(|file| file.is_other());
    let (count, added, removed) = other.fold((0, 0, 0), |(count, added, removed), file| (count + 1, added + file.added, removed + file.removed));
    let all = folder.files.len();
    let is_known = folder.files.iter().any(|file| file.how != How::NotKnown);
    let first = match is_known {
        true => some([("event", Some(page.say.fill(word::QUESTS_CHANGED_OF, &[("count", &count.to_string()), ("all", &all.to_string())]))), ("at", Some(lines_of(added, removed)))]),
        false => some([("quiet", Some(page.say(word::QUESTS_BEFORE_NOT_KNOWN)))]),
    };
    let mut lines = vec![first];
    let mut tree = Tree::default();
    folder.files.iter().for_each(|file| tree.add(&file.path, file));
    let mut left = MOST;
    tree.lines(page, "", 0, picked, &touched, &mut left, &mut lines);
    let not_listed = tree.count().saturating_sub(MOST);
    if left == 0 && not_listed > 0 {
        lines.push(some([("quiet", Some(page.say.fill(word::QUESTS_MORE_FILES, &[("count", &not_listed.to_string())])))]));
    }
    if folder.by_tools > 0 {
        lines.push(some([("event", Some(page.say(word::QUESTS_BY_TOOLS))), ("at", Some(page.count(folder.by_tools, word::QUESTS_FILES_ONE, word::QUESTS_FILES_MANY)))]));
    }
    lines
}

/// A folder with what is in it.
#[derive(Default)]
struct Tree<'a> {
    folders: BTreeMap<String, Tree<'a>>,
    files: Vec<(String, &'a File)>,
}

impl<'a> Tree<'a> {
    fn add(&mut self, path: &str, file: &'a File) {
        match path.split_once('/') {
            Some((folder, rest)) => self.folders.entry(folder.to_string()).or_default().add(rest, file),
            None => self.files.push((path.to_string(), file)),
        }
    }

    fn count(&self) -> usize {
        self.files.len() + self.folders.values().map(Tree::count).sum::<usize>()
    }

    /// Something in it is other than it was, or was opened: then it is unfolded by itself.
    fn is_touched(&self, touched: &Touched) -> bool {
        self.files.iter().any(|(_, file)| file.is_other() || touched.opened.contains(&file.path)) || self.folders.values().any(|tree| tree.is_touched(touched))
    }

    #[allow(clippy::too_many_arguments)]
    fn lines(&self, page: &Page, over: &str, deep: usize, picked: &str, touched: &Touched, left: &mut usize, lines: &mut Vec<Line>) {
        for (name, tree) in &self.folders {
            if *left == 0 {
                return;
            }
            *left -= 1;
            let path = format!("{over}{name}/");
            let is_shut = picked.strip_prefix('!') == Some(&path);
            let is_open = !is_shut && (picked.trim_start_matches('!').starts_with(&path) || tree.is_touched(touched));
            lines.push(some([
                ("text", Some(name.clone())),
                ("fold", Some(if is_open { "open" } else { "shut" }.into())),
                ("deep", (deep > 0).then(|| deep.to_string())),
                ("at", (!is_open).then(|| page.count(tree.count(), word::QUESTS_FILES_ONE, word::QUESTS_FILES_MANY))),
                ("page", Some(FILES.into())),
                ("file", Some(format!("{}{path}", if is_open { "!" } else { "" }))),
            ]));
            if is_open {
                tree.lines(page, &path, deep + 1, picked, touched, left, lines);
            }
        }
        // (What is other first, where not all are listed.)
        let mut files: Vec<&(String, &File)> = self.files.iter().collect();
        if files.len() > *left {
            files.sort_by_key(|(_, file)| !file.is_other());
        }
        for (name, file) in files {
            if *left == 0 {
                return;
            }
            *left -= 1;
            let how = match file.how {
                How::New => Some(page.say(word::QUESTS_FILE_NEW_BARE)),
                How::Gone => Some(page.say(word::QUESTS_FILE_GONE)),
                How::Changed if file.added + file.removed == 0 => Some(page.say(word::QUESTS_FILE_CHANGED_BARE)),
                _ => None,
            };
            let changed = Some(lines_of(file.added, file.removed)).filter(|lines| !lines.is_empty());
            lines.push(some([
                ("text", Some(name.clone())),
                ("sign", touched.opened.contains(&file.path).then(|| "seen".into())),
                ("deep", Some((deep + 1).to_string())),
                ("at", Some([how, changed].into_iter().flatten().collect::<Vec<_>>().join(" "))),
                ("page", Some(FILES.into())),
                ("file", Some(file.path.clone())),
            ]));
        }
    }
}

/// One file: its changed lines with a few around them, each by its number before and after; or its text, as it was.
fn of_one(page: &Page, mission: &Mission, agent: Option<&Agent>, path: &str, touched: &Touched) -> Vec<Line> {
    let (was, is) = page.around.texts(mission, agent, path);
    let file = File::of(path.into(), was.as_deref().map(str::as_bytes), is.as_deref().map(str::as_bytes));
    let mut lines = vec![some([("text", Some(path.into())), ("fold", Some("open".into())), ("open", Some("yes".into())), ("at", Some(lines_of(file.added, file.removed))), ("page", Some(FILES.into()))])];
    if let Some((_, who, at)) = touched.written.iter().find(|(file, ..)| file == path) {
        lines.push(some([("quiet", Some(page.say.fill(word::QUESTS_CHANGED_BY, &[("who", &page.name(mission, who)), ("time", Page::time(at))])))]));
    }
    lines.push(match (&was, &is) {
        (None, None) => some([("quiet", Some(page.say(word::QUESTS_NO_TEXT)))]),
        (Some(was), Some(is)) if was == is => some([("code", Some(cut(page, is)))]),
        _ => match Diff::between(was.as_deref().unwrap_or_default(), is.as_deref().unwrap_or_default()) {
            Ok(diff) => shown(page, &diff),
            Err(why) => some([("quiet", Some(why))]),
        },
    });
    lines
}

fn shown(page: &Page, diff: &Diff) -> Line {
    let (mut lines, mut numbers): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
    let (mut was, mut is) = (0, 0);
    for line in &diff.lines {
        let (words, number) = match line {
            Changed::Kept(words) => {
                (was, is) = (was + 1, is + 1);
                (format!("  {words}"), format!("{was} {is}"))
            }
            Changed::Added(words) => {
                is += 1;
                (format!("+ {words}"), format!(". {is}"))
            }
            Changed::Removed(words) => {
                was += 1;
                (format!("- {words}"), format!("{was} ."))
            }
            Changed::Same(count) => {
                (was, is) = (was + count, is + count);
                (format!("… {}", page.count(*count, word::QUESTS_SAME_LINE, word::QUESTS_SAME_LINES)), ". .".to_string())
            }
        };
        lines.push(words);
        numbers.push(number);
    }
    if let Some(left) = lines.len().checked_sub(MOST_LINES).filter(|left| *left > 0) {
        lines.truncate(MOST_LINES);
        lines.push(format!("… {}", page.say.fill(word::QUESTS_MORE_LINES, &[("count", &left.to_string())])));
        numbers.truncate(MOST_LINES);
    }
    some([("changed", Some(lines.join("\n"))), ("numbers", Some(numbers.join("\n")))])
}

/// The folders on this computer.
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub mod here {
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};
    use std::sync::{LazyLock, Mutex, PoisonError};
    use std::time::SystemTime;

    use super::{File, Folder, How};

    /// The most files that are looked at, and how large one may be to be read.
    const MOST: usize = 5_000;
    const LARGEST: u64 = 2 * 1024 * 1024;

    type Seen = (Option<(SystemTime, u64)>, Option<(SystemTime, u64)>);
    /// What was found of a file, for as long as neither side of it is written: the page is read again with every step.
    static FOUND: LazyLock<Mutex<HashMap<PathBuf, (Seen, File)>>> = LazyLock::new(Mutex::default);

    struct Looks<'a> {
        left_out: &'a [String],
        by_tools: usize,
        looked: usize,
    }

    impl Looks<'_> {
        fn gather(&mut self, folder: &Path, under: &str, files: &mut Vec<String>) {
            let mut entries: Vec<_> = std::fs::read_dir(folder).into_iter().flatten().flatten().collect();
            entries.sort_by_key(|entry| entry.file_name());
            for entry in entries {
                self.looked += 1;
                if self.looked > MOST {
                    return;
                }
                let name = entry.file_name().to_string_lossy().into_owned();
                // (The entry's own kind: a link is not followed out of the folder.)
                let Ok(kind) = entry.file_type() else { continue };
                if name == ".git" || kind.is_symlink() {
                    continue;
                }
                let is_theirs = self.left_out.contains(&name) || kind.is_dir() && name.starts_with('.');
                match (kind.is_dir(), is_theirs) {
                    (true, true) => {
                        let mut theirs = Vec::new();
                        self.gather(&entry.path(), "", &mut theirs);
                        self.by_tools += theirs.len();
                    }
                    (true, false) => self.gather(&entry.path(), &format!("{under}{name}/"), files),
                    (false, true) => self.by_tools += 1,
                    (false, false) => files.push(format!("{under}{name}")),
                }
            }
        }
    }

    fn written(path: &Path) -> Option<(SystemTime, u64)> {
        let about = std::fs::symlink_metadata(path).ok().filter(|about| about.is_file())?;
        Some((about.modified().ok()?, about.len()))
    }

    pub fn folder(now: &Path, before: Option<&Path>, left_out: &[String]) -> Folder {
        let mut looks = Looks { left_out, by_tools: 0, looked: 0 };
        let mut names = Vec::new();
        looks.gather(now, "", &mut names);
        let by_tools = looks.by_tools;
        let before = before.filter(|before| before.is_dir());
        if let Some(before) = before {
            let mut was = Vec::new();
            Looks { left_out, by_tools: 0, looked: 0 }.gather(before, "", &mut was);
            names.extend(was);
        }
        names.sort();
        names.dedup();
        let one = |path: String| {
            let Some(before) = before else { return File { path, how: How::NotKnown, added: 0, removed: 0 } };
            let (was, is) = (before.join(&path), now.join(&path));
            let seen = (written(&was), written(&is));
            let mut found = FOUND.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some((_, file)) = found.get(&is).filter(|(known, _)| *known == seen) {
                return file.clone();
            }
            let is_long = [seen.0, seen.1].into_iter().flatten().any(|(_, long)| long > LARGEST);
            let read = |path: &Path, is_there: bool| (is_there && !is_long).then(|| std::fs::read(path).ok()).flatten();
            let file = match is_long {
                // (Too long to be read each time: by when it was written.)
                true => File { path, how: match seen { (None, _) => How::New, (_, None) => How::Gone, (one, other) if one == other => How::AsItWas, _ => How::Changed }, added: 0, removed: 0 },
                false => File::of(path, read(&was, seen.0.is_some()).as_deref(), read(&is, seen.1.is_some()).as_deref()),
            };
            found.insert(is, (seen, file.clone()));
            file
        };
        Folder { files: names.into_iter().map(one).collect(), by_tools }
    }

    /// A file's text, of a path that stays in the folder and goes over no link.
    pub fn text(folder: &Path, file: &str) -> Option<String> {
        let is_plain = Path::new(file).components().all(|part| matches!(part, std::path::Component::Normal(_)));
        let mut path = folder.to_path_buf();
        for part in Path::new(file).components().filter(|_| is_plain) {
            path.push(part);
            if std::fs::symlink_metadata(&path).ok()?.file_type().is_symlink() {
                return None;
            }
        }
        written(&path).filter(|(_, long)| is_plain && *long <= LARGEST)?;
        std::fs::read_to_string(path).ok()
    }

    #[cfg(all(test, unix))] // (Links are made another way on Windows, where nothing uses this.)
    mod tests {
        use super::*;

        #[test]
        fn a_folder_is_held_against_how_it_was_and_no_link_leads_out_of_it() {
            let root = std::env::temp_dir().join(format!("dry-files-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            let (now, before) = (root.join("now"), root.join("before"));
            let put = |folder: &Path, file: &str, text: &str| {
                let path = folder.join(file);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(path, text).unwrap();
            };
            [(&before, "a.txt", "one\ntwo\n"), (&before, "gone.txt", "x\n"), (&before, "docs/same.md", "s\n"), (&now, "a.txt", "one\n2\nthree\n"), (&now, "docs/same.md", "s\n"), (&now, "new.py", "a\nb\n"), (&now, "node_modules/x/y.js", "y"), (&root, "secret", "s")].iter().for_each(|(folder, file, text)| put(folder, file, text));
            std::os::unix::fs::symlink(root.join("secret"), now.join("link")).unwrap();
            std::os::unix::fs::symlink(&root, now.join("up")).unwrap();
            let found = folder(&now, Some(&before), &["node_modules".to_string()]);
            let told: Vec<(&str, How, usize, usize)> = found.files.iter().map(|file| (file.path.as_str(), file.how, file.added, file.removed)).collect();
            assert_eq!(told, [("a.txt", How::Changed, 2, 1), ("docs/same.md", How::AsItWas, 0, 0), ("gone.txt", How::Gone, 0, 1), ("new.py", How::New, 2, 0)]);
            assert_eq!(found.by_tools, 1);
            // Written again it is looked at again.
            put(&now, "a.txt", "one\ntwo\n");
            assert_eq!(folder(&now, Some(&before), &[]).files.iter().find(|file| file.path == "a.txt").unwrap().how, How::AsItWas);
            // Without how it was, nothing is said of it.
            assert!(folder(&now, None, &[]).files.iter().all(|file| file.how == How::NotKnown));
            assert_eq!(text(&now, "new.py").as_deref(), Some("a\nb\n"));
            for out in ["../secret", "link", "up/secret", "/etc/hosts", "docs/../../secret"] {
                assert_eq!(text(&now, out), None, "{out}");
            }
            std::fs::remove_dir_all(&root).unwrap();
        }
    }
}
