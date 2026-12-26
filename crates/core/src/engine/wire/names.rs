//! A tool's name as it travels to a model, and back.
//!
//! ```text
//!   the run, the prompt, the engine's file     what an API is sent and sends
//!   ──────────────────────────────────────     ─────────────────────────────
//!   read, run-command, goto-phase         ◄──►  read, run-command, goto-phase
//!   calc.add  (a server's tool)           ◄──►  calc__add
//! ```
//!
//! A tool an MCP server brings is named `server.tool` everywhere in dry.
//! The hosted APIs take no dot in a tool's name (letters, digits, `_` and
//! `-` only), and refuse the whole request for one. So on the way out the
//! dot between the server and its tool is written as two underscores, and
//! on the way back the first two underscores are read as that dot. Nothing
//! else changes: dry's own tools have neither, and a server's name has
//! neither (`served.rs` refuses one that has), so the first `__` of a name
//! that comes back can only be the one written here.

use crate::engine::run::Call;
use calls::DOT;
use serde_json::Value;

/// The name to send an API for the tool dry calls `name`.
pub(crate) fn sent(name: &str) -> String {
    name.replacen('.', DOT, 1)
}

/// The name dry has for the tool an API calls `name`.
pub(crate) fn heard(name: &str) -> String {
    name.replacen(DOT, ".", 1)
}

/// One call the model asks for, as this API words it, under the name dry has for its tool.
pub(crate) fn call(api: calls::Api, item: &Value) -> Call {
    let calls::Call { id, name, with } = api.call(item);
    Call { id, name: heard(&name), with }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::declaration::TOOLS;

    #[test]
    fn a_servers_tool_travels_without_its_dot_and_comes_back_with_it() {
        assert_eq!(sent("calc.add"), "calc__add");
        assert_eq!(heard("calc__add"), "calc.add");
        // A tool whose own name has underscores, or dots, keeps them.
        for name in ["calc.add_two", "files.read__all", "git.log.short"] {
            assert_eq!(heard(&sent(name)), name);
        }
        assert_eq!(sent("git.log.short"), "git__log.short");
    }

    #[test]
    fn the_names_of_drys_own_tools_travel_as_they_are() {
        for tool in TOOLS {
            assert_eq!(sent(tool.name), tool.name);
            assert_eq!(heard(tool.name), tool.name, "{} would be read back as another name", tool.name);
        }
        assert_eq!(heard("goto-phase"), "goto-phase");
    }

    #[test]
    fn a_name_sent_holds_only_what_the_hosted_apis_take_when_the_tool_does() {
        let taken = |name: &str| name.chars().all(|letter| letter.is_ascii_alphanumeric() || letter == '_' || letter == '-');
        assert!(taken(&sent("calc.add")));
        assert!(taken(&sent("run-command")));
    }

    /// The ways to the app's own tools (`app.rs`): the two generic tools,
    /// and one named directly, whose dot travels as a server's tool's does.
    #[test]
    fn the_names_of_the_apps_tools_hold_only_what_the_hosted_apis_take() {
        use crate::engine::app;
        use crate::engine::declaration::{APP_CALL, APP_TOOLS};
        let taken = |name: &str| !name.is_empty() && name.len() <= 64 && name.chars().all(|letter| letter.is_ascii_alphanumeric() || letter == '_' || letter == '-');
        for name in [APP_TOOLS.name.to_string(), APP_CALL.name.to_string(), app::named("save_theme"), app::named("allow_opening_sessions")] {
            assert!(taken(&sent(&name)), "{name} is sent as {}", sent(&name));
            assert_eq!(heard(&sent(&name)), name, "{} would be read back as another name", sent(&name));
        }
        assert_eq!(sent("app.save-theme"), "app__save-theme");
    }
}
