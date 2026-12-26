//! Notices on a device whose page is closed: a page asks its browser for an
//! address that notices can be sent to, and gives it to the server.
//!
//! | route             | sends     | gets back |
//! |-------------------|-----------|-----------|
//! | `GET  /v1/push`   | nothing   | `PushKey`: whose notices the browser is to take |
//! | `POST /v1/push`   | `PushTo`  | `Done`    |
//! | `POST /v1/push/off` | `{}`    | `Done`: none is sent to this device any more |
//!
//! Any paired device may: a notice says no more than it may see anyway.

use serde::{Deserialize, Serialize};

/// The server's public key, as a browser takes it: base64url, no padding.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PushKey {
    pub key: String,
}

/// Where a browser takes notices, and what they are sealed with, so that the
/// maker's server that carries them cannot read them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PushTo {
    pub endpoint: String,
    /// The browser's public key, base64url.
    pub p256dh: String,
    /// The browser's secret for this address, base64url.
    pub auth: String,
}
