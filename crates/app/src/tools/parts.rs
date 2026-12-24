//! What the page Every part has open, as a tool. What is done there goes by the calls every kind has.

use super::*;
use crate::parts::Opened;

tool! {
    /// Show one kind of thing on the page Every part, or one thing of it;
    /// with neither, every kind. It changes only what that page shows.
    fn open_part(
        store: &dyn Store,
        /// The kind, or an object for its records: "theme", "projects".
        kind: Option<String>,
        /// The thing's name: "Terminal".
        name: Option<String>,
    ) -> Result<String, String> {
        let opened = Opened { kind: kind.unwrap_or_default().trim().to_string(), name: name.unwrap_or_default().trim().to_string() };
        opened.keep(store)?;
        Ok(format!("{}: open on the page Every part", if opened.name.is_empty() { &opened.kind } else { &opened.name }))
    }
}
