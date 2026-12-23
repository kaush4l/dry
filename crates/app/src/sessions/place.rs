//! Place: the folder a session's terminal starts in, on this computer. The
//! one the person wrote, or their home folder when they wrote none.
//!
//! ```text
//!   (nothing)   ──► the home folder
//!   ~/notes     ──► <home>/notes
//!   /srv/site   ──► /srv/site
//!   notes       ──► refused: where it is would depend on where the app was started
//! ```
//!
//! Unlike an instance's folder (`instances/folders.rs`), nothing is closed
//! here: the home folder itself is fine, and so is the whole disk. A
//! session's program is the person's own shell, with their own rights, and
//! the folder is only where it starts.
//!
//! The desktop's only: a session in a browser page starts in its own
//! machine's home folder (`embedded::folder`), and a phone starts none.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// The real path of the folder written, or of the home folder when none
/// is; or why a terminal cannot start there.
pub fn chosen(typed: Option<&str>) -> Result<String, String> {
    // (`var_os`: the variable as the system has it, text or not.)
    let home = std::env::var_os("HOME").map(PathBuf::from);
    check(typed, home.as_deref())
}

/// `chosen`, with the person's home folder given, so a test can use another.
fn check(typed: Option<&str>, home: Option<&Path>) -> Result<String, String> {
    // A box left blank is no folder written.
    let typed = typed.map(str::trim).filter(|typed| !typed.is_empty());
    let (written, said) = match (typed, home) {
        (None, Some(home)) => (home.to_path_buf(), "your home folder".to_string()),
        (None, None) => return Err("The system names no home folder: write the folder the terminal starts in, by its whole path.".to_string()),
        (Some(typed), _) if typed.starts_with('/') => (PathBuf::from(typed), format!("{typed:?}")),
        // (`strip_prefix`: what comes after `~`, or `None` when it does not start so.)
        (Some(typed), home) => match (typed.strip_prefix('~'), home) {
            (Some(""), Some(home)) => (home.to_path_buf(), format!("{typed:?}")),
            (Some(rest), Some(home)) if rest.starts_with('/') => (home.join(rest.trim_start_matches('/')), format!("{typed:?}")),
            _ => return Err(format!("{typed:?}: write the folder's whole path, such as ~/notes.")),
        },
    };
    let real = std::fs::canonicalize(&written).map_err(|problem| match problem.kind() {
        ErrorKind::NotFound => format!("{said}: there is no folder there. Make it first, or name none to start in your home folder."),
        _ => format!("{said}: the folder cannot be opened: {problem}."),
    })?;
    if !real.is_dir() {
        return Err(format!("{said}: is a file, not a folder."));
    }
    // (`to_str`: `None` for a path that is not text.)
    real.to_str().map(str::to_string).ok_or_else(|| format!("{said}: its path is not text, so it cannot be kept."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_terminal_starts_in_the_folder_written_or_at_home() {
        let home = std::env::temp_dir().join(format!("dry-session-place-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join("notes")).unwrap();
        std::fs::write(home.join("notes/a.txt"), "a\n").unwrap();
        let home = std::fs::canonicalize(&home).unwrap();
        let real = |inside: &str| Ok(home.join(inside).to_string_lossy().trim_end_matches('/').to_string());

        assert_eq!(check(None, Some(&home)), real(""));
        assert_eq!(check(Some("  "), Some(&home)), real(""));
        assert_eq!(check(Some("~"), Some(&home)), real(""));
        assert_eq!(check(Some("~/notes"), Some(&home)), real("notes"));
        assert_eq!(check(Some(&format!("{}/notes/", home.display())), None), real("notes"));

        assert_eq!(check(Some("notes"), Some(&home)), Err("\"notes\": write the folder's whole path, such as ~/notes.".to_string()));
        assert_eq!(check(Some("~notes"), Some(&home)), Err("\"~notes\": write the folder's whole path, such as ~/notes.".to_string()));
        assert_eq!(check(Some("~/notes/a.txt"), Some(&home)), Err("\"~/notes/a.txt\": is a file, not a folder.".to_string()));
        assert!(check(Some("~/nowhere"), Some(&home)).unwrap_err().starts_with("\"~/nowhere\": there is no folder there."));
        assert!(check(None, None).unwrap_err().starts_with("The system names no home folder"));
        std::fs::remove_dir_all(&home).unwrap();
    }
}
