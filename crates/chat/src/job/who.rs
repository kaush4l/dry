//! who.rs: a role that was narrowed for one quest alone.

use serde::{Deserialize, Serialize};


/// A role narrowed, for one quest alone.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SubAgent {
    pub name: String,
    /// The role it is made from.
    pub is: String,
    /// What it is told beside the task, after its role's own rules.
    #[serde(default)]
    pub told: String,
    /// The calls of the role that it has not.
    #[serde(default)]
    pub without: Vec<String>,
}
