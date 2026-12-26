//! The network, as the home page shows it: this app as a server (other
//! devices steer its instances), and this app as a client (it steers a
//! server's). Everything here is the wish and the cards' words; nothing
//! here opens a socket. The desktop's `serve/` and `connect/` do the
//! network, and fill a `Network` for the page from what they hold; the
//! tools that reach them are named in `host.rs`.
//!
//! The server is switched by the person's wish, a document in the store,
//! as every other choice of theirs is. A tool only writes the wish; the
//! host, when it next looks, makes the server as the wish says
//! (`serve::Serving::keep_up`). So a press, a `--call` and an agent all
//! switch it the same way.
//!
//! ```text
//!   server/wish.json   { "on": true, "port": 8443, "name": "dry",
//!                        "may_start": false, "may_answer": true, "pairing": 1765832400,
//!                        "may_see_sessions": false, "may_type": false, "may_open_sessions": false,
//!                        "pairing_as": "watch", "pairing_by_name": true }
//! ```
//!
//! `pairing_as` is what makes a pairing code a remote control's: the
//! person chose "Watch only" or "Remote control" here, and the phone that
//! scans the code's QR picture is let in as exactly that, in the place of
//! the remote control there was (`remote_card`, `remote_code`; the server's `grants.rs`
//! says what each may do). Such a device is asked of its grant alone, and
//! of none of the switches above. Without it a code pairs a device the
//! ordinary way, as it always did.
//!
//! The last three are what a paired device may do with the sessions, the
//! terminals this machine runs: see them, type into them, open them. Each
//! is off until the person switches it on, and each is read from this
//! document at every request a device makes (`serve/sessions.rs`), so a
//! switch counts from the moment it is written. Typing is a shell on this
//! machine as the person: the card says so, in those words.
//!
//! | object       | records                                   | from             |
//! |--------------|-------------------------------------------|------------------|
//! | `server`     | one: off or on, and its buttons           | `server_card`    |
//! | `pairing`    | one while word::PAIRING_PAIR is open         | `pairing_card`   |
//! | `devices`    | one per paired device                     | `device_lines`   |
//! | `remote`     | one where this app can serve: how to make a phone its remote control | `remote_card` |
//! | `remote-code` | one while a code for a remote control is open | `remote_code`  |
//! | `remote-phone` | one for the phone that is the remote control | `remote_phones` |
//! | `connection` | one while this app is connected           | `connection_card`|
//! | `connect`    | one: the link and address boxes           | `connect_card`   |
//! | `asking-there` | one: the two buttons that ask the server | `asking_there`  |
//! | `looked`     | one after a server was looked at by address | `looked_card`  |

use dry_core::ui::{Language, Word, word};
use dry_core::Record;
use dry_core::instances::Link;
use dry_core::remote::Grant;
use serde::{Deserialize, Serialize};

use crate::host::{self, CANNOT_CONNECT, CANNOT_SERVE};
use crate::store::Store;

/// Where the server's wish is kept.
pub const WISH: &str = "server/wish.json";

/// The port the server listens on unless the wish names another.
pub const PORT: u16 = 8443;

/// What the person wants of the server. Plain data, kept as `WISH`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Wish {
    /// It should listen.
    pub on: bool,
    pub port: u16,
    /// The name other devices see it by.
    pub name: String,
    /// Paired devices may start new instances, not only steer.
    pub may_start: bool,
    /// Paired devices may answer an instance's question (say yes to a
    /// command it would run here). On unless the person switches it off.
    // (`default = …`: a wish kept before this switch existed reads as on.)
    #[serde(default = "answering_by_default")]
    pub may_answer: bool,
    /// word::PAIRING_PAIR is open, since this time (seconds since 1970).
    pub pairing: Option<u64>,
    /// Paired devices may see the sessions: their list, each screen, and
    /// what each program writes as it writes. Off unless switched on.
    // (`default`: a wish kept before these three switches existed reads
    // each as off.)
    #[serde(default)]
    pub may_see_sessions: bool,
    /// Paired devices may type into a session, size it, stop it and remove
    /// it: a shell on this machine, as the person. Off unless switched on.
    #[serde(default)]
    pub may_type: bool,
    /// Paired devices may open a session of a kind there is, and an ended
    /// one again. Off unless switched on.
    #[serde(default)]
    pub may_open_sessions: bool,
    /// What the device that trades the open pairing code is let in as:
    /// this machine's one remote control, with this grant. `None`: the
    /// code pairs a device the ordinary way.
    // (`default`: a wish kept before there were grants reads as none.)
    #[serde(default)]
    pub pairing_as: Option<Grant>,
    /// The link of the open pairing code names this machine by the name
    /// the home network knows it by (`studio.local`), not by its address.
    #[serde(default)]
    pub pairing_by_name: bool,
}

impl Default for Wish {
    fn default() -> Wish {
        Wish {
            on: false,
            port: PORT,
            name: "dry".to_string(),
            may_start: false,
            may_answer: true,
            pairing: None,
            may_see_sessions: false,
            may_type: false,
            may_open_sessions: false,
            pairing_as: None,
            pairing_by_name: false,
        }
    }
}

/// Paired devices may answer questions until the person says otherwise.
fn answering_by_default() -> bool {
    true
}

/// The wish as kept; as built in when none is.
pub fn wish(store: &dyn Store) -> Result<Wish, String> {
    let Some(bytes) = store.read_bytes(WISH)? else { return Ok(Wish::default()) };
    serde_json::from_slice(&bytes).map_err(|e| format!("{WISH}: {e}"))
}

/// Keep the wish.
pub fn keep_wish(store: &dyn Store, wish: &Wish) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(wish).map_err(|e| e.to_string())?;
    store.write_bytes(WISH, &bytes)
}

/// Turn the server on or off. Turning it off also closes word::PAIRING_PAIR.
pub fn switch(store: &dyn Store, on: bool) -> Result<String, String> {
    if let (true, Some(why)) = (on, CANNOT_SERVE) {
        return Err(crate::words::spoken(store).say(why).to_string());
    }
    let mut wish = wish(store)?;
    wish.on = on;
    if !on {
        wish.pairing = None;
    }
    keep_wish(store, &wish)?;
    match on {
        true => Ok(format!("the server is to listen on port {}", wish.port)),
        false => Ok("the server is to stop".to_string()),
    }
}

/// Open word::PAIRING_PAIR (a new code is made) or close it (no code is open).
/// A device pairs with a listening server, so opening it turns an off
/// server on. `now` is in seconds since 1970.
pub fn pairing(store: &dyn Store, open: bool, now: u64) -> Result<String, String> {
    if let (true, Some(why)) = (open, CANNOT_SERVE) {
        return Err(crate::words::spoken(store).say(why).to_string());
    }
    let mut wish = wish(store)?;
    let was_off = !wish.on;
    wish.on = wish.on || open;
    wish.pairing = open.then(|| pressed_at(&wish, now));
    // An ordinary code: it carries no grant, whatever the last one did.
    wish.pairing_as = None;
    wish.pairing_by_name = false;
    keep_wish(store, &wish)?;
    match (open, was_off) {
        (true, true) => Ok("the server is to listen, and show a pairing code".to_string()),
        (true, false) => Ok("a pairing code is to be shown".to_string()),
        (false, _) => Ok("no pairing code is open".to_string()),
    }
}

/// Open a pairing code for this machine's remote control: the phone that
/// trades it (by scanning its QR picture) is let in with `grant`, and
/// takes the place of the remote control there was, at the moment it
/// pairs. Opening it turns an off server on, as `pairing` does. `by_name`:
/// the link names this machine by the name the home network knows it by,
/// when it has one. `now` is in seconds since 1970.
pub fn pairing_as(store: &dyn Store, grant: Grant, by_name: bool, now: u64) -> Result<String, String> {
    if let Some(why) = CANNOT_SERVE {
        return Err(crate::words::spoken(store).say(why).to_string());
    }
    let mut wish = wish(store)?;
    let was_off = !wish.on;
    wish.on = true;
    wish.pairing = Some(pressed_at(&wish, now));
    wish.pairing_as = Some(grant);
    wish.pairing_by_name = by_name;
    keep_wish(store, &wish)?;
    let listens = if was_off { "the server is to listen on your home network, and " } else { "" };
    Ok(format!("{listens}a code for a remote control is to be shown: the phone that scans it is let in so that {}", grant.says()))
}

/// The time a press of "pair" is kept as: now, or a second after the last
/// press when that was within this same second. The host opens a new code
/// when this time changes, so two presses never share one code: "Watch
/// only" and then "Remote control" at once is a code for a remote control.
fn pressed_at(wish: &Wish, now: u64) -> u64 {
    match wish.pairing {
        Some(before) if before >= now => before.saturating_add(1),
        _ => now,
    }
}

/// Let paired devices start new instances, or only steer.
pub fn allow_starting(store: &dyn Store, yes: bool) -> Result<String, String> {
    let mut wish = wish(store)?;
    wish.may_start = yes;
    keep_wish(store, &wish)?;
    match yes {
        true => Ok("paired devices may start instances".to_string()),
        false => Ok("paired devices may only steer instances".to_string()),
    }
}

/// Let paired devices answer an instance's questions, or not.
pub fn allow_answering(store: &dyn Store, yes: bool) -> Result<String, String> {
    let mut wish = wish(store)?;
    wish.may_answer = yes;
    keep_wish(store, &wish)?;
    match yes {
        true => Ok("paired devices may answer an instance's questions".to_string()),
        false => Ok("only this machine answers an instance's questions".to_string()),
    }
}

/// Let paired devices see the sessions here, or not.
pub fn allow_seeing_sessions(store: &dyn Store, yes: bool) -> Result<String, String> {
    let mut wish = wish(store)?;
    wish.may_see_sessions = yes;
    keep_wish(store, &wish)?;
    match yes {
        true => Ok("paired devices may see the sessions here, and what each program writes".to_string()),
        false => Ok("paired devices do not see the sessions here".to_string()),
    }
}

/// Let paired devices type into the sessions here, or not.
pub fn allow_typing(store: &dyn Store, yes: bool) -> Result<String, String> {
    let mut wish = wish(store)?;
    wish.may_type = yes;
    keep_wish(store, &wish)?;
    match yes {
        true => Ok("paired devices may type into the sessions here: a shell on this machine, as you, as powerful as SSH".to_string()),
        false => Ok("only this machine types into the sessions here".to_string()),
    }
}

/// Let paired devices open sessions here, or not.
pub fn allow_opening_sessions(store: &dyn Store, yes: bool) -> Result<String, String> {
    let mut wish = wish(store)?;
    wish.may_open_sessions = yes;
    keep_wish(store, &wish)?;
    match yes {
        true => Ok("paired devices may open sessions here, of the kinds there are, in your home folder".to_string()),
        false => Ok("only this machine opens sessions here".to_string()),
    }
}

/// "yes" or "no", as a page's button sends it, as a true-or-false.
pub fn yes_or_no(answer: &str) -> Result<bool, String> {
    match answer {
        "yes" => Ok(true),
        "no" => Ok(false),
        other => Err(format!("{other:?}: the answer is yes or no")),
    }
}

/// Everything the network cards show. Plain data: the window fills it from
/// the server and the connection it holds; without a window, only the
/// wish is known (`from_store`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Network {
    pub server: ServerCard,
    pub link: LinkCard,
}

/// What the server card shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ServerCard {
    /// Why this app cannot be a server here, when it cannot.
    pub cannot: Option<Word>,
    pub wish: Wish,
    /// Where devices reach it, `192.168.1.20:8443`, while it listens.
    pub listening: Option<String>,
    /// Why it could not start, while the wish is still on.
    pub problem: Option<String>,
    /// The pairing code open now, if one is.
    pub invite: Option<Invited>,
    pub devices: Vec<DeviceLine>,
}

/// An open pairing code, as the person reads it.
#[derive(Clone, Debug, PartialEq)]
pub struct Invited {
    /// `ABC-234`.
    pub code: String,
    /// The link the QR picture holds.
    pub link: String,
    /// The words the other device shows, to compare: `K7Q2-M9XA-…`.
    pub check: String,
    /// `192.168.1.20:8443`, or `studio.local:8443` when the link names
    /// this machine by its name.
    pub address: String,
    /// What the device that trades this code is let in as: the remote
    /// control, with this grant. `None`: an ordinary pairing. As the
    /// server's door has it, not as the wish asked for it.
    pub grant: Option<Grant>,
    /// When the code runs out, in seconds since 1970.
    pub until: u64,
    /// The link names this machine by its name on the home network.
    pub named: bool,
}

/// One paired device.
#[derive(Clone, Debug, PartialEq)]
pub struct DeviceLine {
    pub id: String,
    pub name: String,
    /// When it paired, and last opened the stream of changes, in seconds since 1970.
    pub paired: u64,
    pub seen: u64,
    /// It is this machine's one remote control.
    pub remote: bool,
    /// What it may do, when it has a grant: one without is asked of the
    /// switches for paired devices.
    pub grant: Option<Grant>,
}

/// What the connection card shows.
#[derive(Clone, Debug, PartialEq)]
pub struct LinkCard {
    /// Why this app cannot connect here, when it cannot.
    pub cannot: Option<Word>,
    /// How the instances shown are reached: `Here` while not connected.
    pub link: Link,
    /// The server's name, once it said hello.
    pub name: String,
    /// What the server refused lately, oldest first.
    pub notes: Vec<String>,
    /// A server looked at by its address, waiting for the person to check
    /// its words and give its code.
    pub looked: Option<LookedAt>,
    /// What a press is doing on another machine right now, while it runs:
    /// `Connecting…` (`connect/press.rs`).
    pub working: Option<Word>,
}

impl Default for LinkCard {
    fn default() -> LinkCard {
        LinkCard { cannot: CANNOT_CONNECT, link: Link::Here, name: String::new(), notes: Vec::new(), looked: None, working: None }
    }
}

/// The words the looked card shows of a server looked at, before pairing by
/// code. What is kept of it (its pin too) is the client's
/// (`dry_client::Looked`, in `connect/`).
#[derive(Clone, Debug, PartialEq)]
pub struct LookedAt {
    pub name: String,
    /// `192.168.1.30:8443`.
    pub to: String,
    /// The words to compare with the server's screen.
    pub check: String,
}

impl Network {
    /// What is known without a window: the wish only. The server does not
    /// listen and nothing is connected.
    /// A wish that cannot be read shows as built in; the tools that change
    /// it say why it cannot be read.
    pub fn from_store(store: &dyn Store) -> Network {
        let wish = wish(store).unwrap_or_default();
        let server = ServerCard { cannot: CANNOT_SERVE, wish, ..ServerCard::default() };
        Network { server, link: LinkCard::default() }
    }
}

/// The server card: off or on, where it is reached, and its buttons. A
/// button's words are blank while it cannot be used, which hides it.
pub fn server_card(card: &ServerCard, language: &Language) -> Record {
    let wish = &card.wish;
    let state = match (&card.cannot, wish.on, &card.listening, &card.problem) {
        (Some(why), _, _, _) => language.say(*why).to_string(),
        (None, false, _, _) => language.say(word::PAIRING_OFF).to_string(),
        (None, true, Some(address), _) => language.fill(word::PAIRING_ON, &[("address", address)]),
        (None, true, None, Some(problem)) => language.fill(word::PAIRING_FAILED, &[("why", problem)]),
        (None, true, None, None) => language.say(word::PAIRING_STARTING).to_string(),
    };
    let can = card.cannot.is_none();
    // The switches for paired devices mean something only while it is on.
    let on = can && wish.on;
    let starting = match wish.may_start {
        true => word::PAIRING_MAY_START,
        false => word::PAIRING_ONLY_STEER,
    };
    let answering = match wish.may_answer {
        true => word::PAIRING_MAY_ANSWER,
        false => word::PAIRING_ONLY_HERE_ANSWERS,
    };
    let seeing = match wish.may_see_sessions {
        true => word::PAIRING_MAY_SEE,
        false => word::PAIRING_MAY_NOT_SEE,
    };
    // Said while it is off too: that is when the person decides.
    let typing = match wish.may_type {
        true => word::PAIRING_MAY_TYPE,
        false => word::PAIRING_ONLY_HERE_TYPES,
    };
    let opening = match wish.may_open_sessions {
        true => word::PAIRING_MAY_OPEN,
        false => word::PAIRING_ONLY_HERE_OPENS,
    };
    let words = |shown: bool, words: Word| if shown { language.say(words).to_string() } else { String::new() };
    record(
        "server",
        &[
            ("state", state),
            ("start", words(can && !wish.on, word::PAIRING_TURN_ON)),
            ("stop", words(can && wish.on, word::PAIRING_TURN_OFF)),
            // (Offered again once the code open was a remote control's:
            // that one has a card of its own, `remote_code`.)
            ("pair", words(card.listening.is_some() && (wish.pairing.is_none() || wish.pairing_as.is_some()), word::PAIRING_PAIR)),
            ("starting", words(on, starting)),
            ("allow", words(on && !wish.may_start, word::PAIRING_LET_START)),
            ("forbid", words(on && wish.may_start, word::PAIRING_LET_STEER)),
            ("answering", words(on, answering)),
            ("answer-yes", words(on && !wish.may_answer, word::PAIRING_LET_ANSWER)),
            ("answer-no", words(on && wish.may_answer, word::PAIRING_ANSWER_HERE)),
            ("seeing", words(on, seeing)),
            ("see-yes", words(on && !wish.may_see_sessions, word::PAIRING_LET_SEE)),
            ("see-no", words(on && wish.may_see_sessions, word::PAIRING_SEE_HERE)),
            ("typing", words(on, typing)),
            ("type-yes", words(on && !wish.may_type, word::PAIRING_LET_TYPE)),
            ("type-no", words(on && wish.may_type, word::PAIRING_TYPE_HERE)),
            ("opening", words(on, opening)),
            ("open-yes", words(on && !wish.may_open_sessions, word::PAIRING_LET_OPEN)),
            ("open-no", words(on && wish.may_open_sessions, word::PAIRING_OPEN_HERE)),
        ],
    )
}

/// The pairing card, while word::PAIRING_PAIR is open on a listening server:
/// the code, the link and its QR picture, and the words to compare. With no
/// code open (it was used, it ran out, or too many wrong ones were tried),
/// it says so, and offers a new one.
pub fn pairing_card(card: &ServerCard, language: &Language) -> Vec<Record> {
    if card.wish.pairing.is_none() || card.listening.is_none() {
        return Vec::new();
    }
    // A code for a remote control is shown on its own card (`remote_code`),
    // with what it gives; here it would read as an ordinary pairing.
    if card.wish.pairing_as.is_some() || card.invite.as_ref().is_some_and(|invite| invite.grant.is_some()) {
        return Vec::new();
    }
    let Some(invite) = &card.invite else {
        let gone = language.say(word::PAIRING_NO_CODE);
        return vec![record("pairing", &[("code", gone.to_string()), ("again", language.say(word::PAIRING_PAIR_AGAIN).to_string())])];
    };
    let about = language.fill(word::PAIRING_ABOUT_CODE, &[("address", &invite.address)]);
    vec![record(
        "pairing",
        &[
            ("code", language.fill(word::PAIRING_CODE, &[("code", &invite.code)])),
            ("about", about),
            ("link", invite.link.clone()),
            ("check", language.fill(word::PAIRING_CHECK, &[("words", &invite.check)])),
        ],
    )]
}

/// One line per paired device: its name, when it paired and was last
/// seen, and, of one with a grant, that it is the remote control and what
/// it may do.
pub fn device_lines(card: &ServerCard, language: &Language) -> Vec<Record> {
    let mut lines = Vec::new();
    for device in &card.devices {
        let when = language.fill(word::PAIRING_SEEN, &[("paired", &time(device.paired, language)), ("seen", &time(device.seen, language))]);
        let may = match (device.remote, device.grant) {
            (true, Some(grant)) => format!(" {}", language.fill(word::PAIRING_REMOTE_MAY, &[("may", language.say(may(grant)))])),
            (false, Some(grant)) => format!(" {}", language.fill(word::PAIRING_GRANT, &[("may", language.say(may(grant)))])),
            (true, None) => format!(" {}", language.say(word::PAIRING_REMOTE_NO_GRANT)),
            (false, None) => String::new(),
        };
        lines.push(record(&device.id, &[("name", device.name.clone()), ("paired", format!("{when}{may}"))]));
    }
    lines
}

/// What a grant lets a device do, as the person reads it.
fn may(grant: Grant) -> Word {
    match grant {
        Grant::Watch => word::PAIRING_MAY_WATCH,
        Grant::Control => word::PAIRING_MAY_CONTROL,
    }
}

/// The remote-control card: how to make a phone this machine's remote
/// control. One record wherever this app can serve. The two buttons, each
/// with its sentence, while no code for one is open (they then pair the
/// first phone, or a new one in the old one's place); and that this
/// machine listens on the home network, or will once one is pressed.
/// The open code is `remote_code`, and the phone paired `remote_phones`:
///
/// | state | `remote` | `remote-code` | `remote-phone` |
/// |-------|----------|---------------|----------------|
/// | no remote control yet | the two buttons | none | none |
/// | a code is open | no button | the picture, the code, until when | the phone it would replace, if one is paired |
/// | a phone is paired | the two buttons, for a new phone | none | its name, what it may do, change, revoke |
///
/// A button's words are blank while it cannot be used, which hides it.
pub fn remote_card(card: &ServerCard, language: &Language) -> Vec<Record> {
    if card.cannot.is_some() {
        return Vec::new();
    }
    let open = open_for_a_remote(card).is_some();
    let paired = card.devices.iter().any(|device| device.remote);
    let (watch, control) = match paired {
        true => (word::PAIRING_NEW_WATCH, word::PAIRING_NEW_CONTROL),
        false => (word::PAIRING_WATCH, word::PAIRING_CONTROL),
    };
    let port = card.wish.port;
    // Said before the press that switches the server on, and while it
    // listens; while it is starting, or could not, the server card says so.
    let listens = match (card.listening.is_some(), card.wish.on) {
        (true, _) => language.fill(word::PAIRING_LISTENS, &[("port", &port.to_string())]),
        (false, false) => language.fill(word::PAIRING_WILL_LISTEN, &[("port", &port.to_string())]),
        (false, true) => String::new(),
    };
    let words = |shown: bool, words: Word| if shown { language.say(words).to_string() } else { String::new() };
    vec![record(
        "remote",
        &[
            ("about", language.say(word::PAIRING_ABOUT_REMOTE).to_string()),
            ("watch-about", words(!open, word::PAIRING_WATCH_ONLY)),
            ("control-about", words(!open, word::PAIRING_REMOTE_CONTROL)),
            ("watch", words(!open, watch)),
            ("control", words(!open, control)),
            ("listens", listens),
        ],
    )]
}

/// The code open on the server for a remote control, with the grant it
/// carries. Open means open on the server: its door says what the code
/// gives, whatever the wish asked for.
fn open_for_a_remote(card: &ServerCard) -> Option<(&Invited, Grant)> {
    let invite = card.invite.as_ref()?;
    Some((invite, invite.grant?))
}

/// The code open for a remote control, while one is: its QR picture and
/// code, until when it works, what the phone that scans it may do, whom it
/// replaces, and the note on the browser's warning.
pub fn remote_code(card: &ServerCard, language: &Language) -> Vec<Record> {
    let Some((invite, grant)) = open_for_a_remote(card) else { return Vec::new() };
    let replaces = match card.devices.iter().find(|device| device.remote) {
        Some(remote) => language.fill(word::PAIRING_REPLACES, &[("name", &remote.name)]),
        None => String::new(),
    };
    let by_address = if invite.named { language.say(word::PAIRING_BY_ADDRESS) } else { "" };
    vec![record(
        "remote-code",
        &[
            ("link", invite.link.clone()),
            ("code", language.fill(word::PAIRING_CODE, &[("code", &invite.code)])),
            ("waiting", language.fill(word::PAIRING_WAITING, &[("time", &clock(invite.until, language)), ("may", language.say(may(grant)))])),
            ("replaces", replaces),
            ("certificate", language.say(word::PAIRING_CERTIFICATE).to_string()),
            ("opened-as", grant.word().to_string()),
            ("by-address", by_address.to_string()),
        ],
    )]
}

/// The phone that is this machine's remote control, when one is: its
/// name, what it may do, and the words of the button that changes that.
/// (More than one only in a list written by hand: each is shown.)
pub fn remote_phones(card: &ServerCard, language: &Language) -> Vec<Record> {
    let mut phones = Vec::new();
    for device in card.devices.iter().filter(|device| device.remote) {
        let may = match device.grant {
            Some(grant) => language.fill(word::PAIRING_REMOTE_MAY, &[("may", language.say(may(grant)))]),
            None => language.say(word::PAIRING_REMOTE_NO_GRANT).to_string(),
        };
        let words = |shown: bool, words: Word| if shown { language.say(words).to_string() } else { String::new() };
        phones.push(record(
            &device.id,
            &[
                ("name", device.name.clone()),
                ("may", may),
                ("to-watch", words(device.grant != Some(Grant::Watch), word::PAIRING_MAKE_WATCH)),
                ("to-control", words(device.grant != Some(Grant::Control), word::PAIRING_MAKE_CONTROL)),
            ],
        ));
    }
    phones
}

/// The connection card, while this app is connected (or cannot connect
/// here): how the link stands, and what the server refused last.
pub fn connection_card(card: &LinkCard, language: &Language) -> Vec<Record> {
    if let Some(why) = &card.cannot {
        return vec![record("connection", &[("state", language.say(*why).to_string())])];
    }
    if let Some(working) = &card.working {
        return vec![record("connection", &[("state", language.say(*working).to_string())])];
    }
    let server = if card.name.is_empty() { language.say(word::LIVE_THE_SERVER) } else { &card.name };
    let state = match &card.link {
        Link::Here => return Vec::new(),
        Link::Connecting { to } => language.fill(word::PAIRING_CONNECTING_TO, &[("address", to)]),
        Link::Live { to } => language.fill(word::PAIRING_LIVE, &[("server", server), ("address", to)]),
        Link::Lost { to, why } => language.fill(word::PAIRING_LOST, &[("address", to), ("why", why)]),
        Link::Removed { to } => language.fill(word::PAIRING_REMOVED, &[("address", to)]),
    };
    let last = card.notes.last().cloned().unwrap_or_default();
    vec![record("connection", &[("state", state), ("about", last), ("disconnect", language.say(word::PAIRING_DISCONNECT).to_string())])]
}

/// The instances' own words on the home page, as the link stands: where
/// they run (`here`), the + button's words while a new one may be started
/// (`new`), and, while none is shown, what the person can do about it
/// (`hint`). Removed by its server, nothing is hinted: the connection card
/// says what to do.
pub fn starting(card: &LinkCard, may_start: bool, none_shown: bool, language: &Language) -> Record {
    starting_where(card, may_start, none_shown, host::CANNOT_RUN_HERE, language)
}

/// `starting`, on a host where instances run (`cannot_run_here` is `None`)
/// or not (a phone): kept apart so a test on a computer reads a phone's words.
fn starting_where(card: &LinkCard, may_start: bool, none_shown: bool, cannot_run_here: Option<Word>, language: &Language) -> Record {
    let server = if card.name.is_empty() { language.say(word::LIVE_THE_SERVER) } else { &card.name };
    let here = match &card.link {
        Link::Here => language.say(word::PAIRING_AGENTS_HERE).to_string(),
        Link::Removed { to } => language.fill(word::PAIRING_AGENTS_GONE, &[("address", to)]),
        _ => language.fill(word::PAIRING_AGENTS_THERE, &[("server", server)]),
    };
    let removed = matches!(card.link, Link::Removed { .. });
    let hint = match (none_shown && !removed, may_start) {
        (false, _) => String::new(),
        (true, true) => language.say(word::PAIRING_START_ONE).to_string(),
        (true, false) => match (&card.link, cannot_run_here) {
            (Link::Here, Some(why)) => language.say(why).to_string(),
            _ => language.fill(word::PAIRING_NO_STARTING, &[("server", server)]),
        },
    };
    // With a folder to choose, the form has the button instead (`new_instance`).
    let plain = may_start && !can_choose_folder(card, may_start);
    let new = if plain { language.say(word::NEW_INSTANCE_CARD_NEW).to_string() } else { String::new() };
    let no_folder = match (plain, &card.link) {
        (false, _) => String::new(),
        (true, Link::Here) => host::CANNOT_CHOOSE_FOLDER.map(|why| language.say(why)).unwrap_or_default().to_string(),
        (true, _) => language.fill(word::PAIRING_FOLDER_THERE, &[("server", server)]),
    };
    record("starting", &[("new", new), ("no-folder", no_folder), ("here", here), ("hint", hint)])
}

/// Whether a new instance's folder can be chosen here: only for one that
/// will run on this machine, at its own window.
fn can_choose_folder(card: &LinkCard, may_start: bool) -> bool {
    may_start && card.link == Link::Here && host::CANNOT_CHOOSE_FOLDER.is_none()
}

/// The form that starts an instance in a folder of the person's, or a new
/// one; none where no folder can be chosen, and `starting` says why.
pub fn new_instance(card: &LinkCard, may_start: bool, language: &Language) -> Vec<Record> {
    if !can_choose_folder(card, may_start) {
        return Vec::new();
    }
    let about = language.say(word::PAIRING_ABOUT_FOLDER);
    vec![record("new-instance", &[("about", about.to_string())])]
}

/// The boxes to connect with: always, where this app can connect. While
/// connected, they connect to another server instead.
pub fn connect_card(card: &LinkCard, language: &Language) -> Vec<Record> {
    // (A browser page is a client of the computer that served it, and of no other.)
    if card.cannot.is_some() || CANNOT_CONNECT.is_some() {
        return Vec::new();
    }
    let title = match card.link {
        Link::Here => language.say(word::PAIRING_CONNECT),
        _ => language.say(word::PAIRING_CONNECT_ANOTHER),
    };
    vec![record("connect", &[("title", title.to_string())])]
}

/// The buttons that ask the server this app is paired with, where this app
/// can connect to one.
pub fn asking_there(card: &LinkCard, language: &Language) -> Vec<Record> {
    if card.cannot.is_some() || CANNOT_CONNECT.is_some() {
        return Vec::new();
    }
    let say = |word| language.say(word).to_string();
    vec![record("asking-there", &[("ask", say(word::SETTINGS_PAIRING_SESSIONS_THERE)), ("shell", say(word::SETTINGS_PAIRING_SHELL_THERE))])]
}

/// The server looked at by its address: its words to compare, and the box
/// for its code.
pub fn looked_card(card: &LinkCard, language: &Language) -> Vec<Record> {
    let Some(looked) = &card.looked else { return Vec::new() };
    let about = language.fill(word::PAIRING_ABOUT_LOOKED, &[("name", &looked.name), ("address", &looked.to)]);
    vec![record("looked", &[("check", language.fill(word::PAIRING_CHECK, &[("words", &looked.check)])), ("about", about)])]
}

/// The time, as a person reads it: `15 Dec, 21:04`.
pub fn time(seconds: u64, language: &Language) -> String {
    let Ok(seconds) = i64::try_from(seconds) else { return language.say(word::PAIRING_A_WHILE_AGO).to_string() };
    match chrono::DateTime::from_timestamp(seconds, 0) {
        Some(utc) => crate::words::moment(&utc.with_timezone(&chrono::Local), language),
        None => language.say(word::PAIRING_A_WHILE_AGO).to_string(),
    }
}

/// The time of day, as a person reads it: `21:04`.
fn clock(seconds: u64, language: &Language) -> String {
    let Ok(seconds) = i64::try_from(seconds) else { return language.say(word::PAIRING_SOON).to_string() };
    match chrono::DateTime::from_timestamp(seconds, 0) {
        Some(utc) => utc.with_timezone(&chrono::Local).format("%H:%M").to_string(),
        None => language.say(word::PAIRING_SOON).to_string(),
    }
}

/// A record with these values; a blank one is left out, as a value not given.
fn record(id: &str, values: &[(&str, String)]) -> Record {
    let mut kept = Vec::new();
    for (name, words) in values {
        if !words.trim().is_empty() {
            kept.push((name.to_string(), words.clone()));
        }
    }
    Record { id: id.to_string(), values: kept }
}

/// A server that is on, with word::PAIRING_PAIR open and one device paired;
/// and a connection that is live, with a server looked at too: what
/// `--check` draws, so every card is measured.
#[cfg(not(target_family = "wasm"))]
pub fn sample() -> Network {
    let wish = Wish { on: true, pairing: Some(1), ..Wish::default() };
    let invite = Invited {
        code: "ABC-234".to_string(),
        link: "https://192.168.1.20:8443/#pair=ABC234&pin=AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8".to_string(),
        check: "K7Q2-M9XA-P4RT-W8ZN".to_string(),
        address: "192.168.1.20:8443".to_string(),
        grant: None,
        until: 1_765_830_300,
        named: false,
    };
    let phone = DeviceLine { id: "d1".to_string(), name: "Sam's phone".to_string(), paired: 1_765_800_000, seen: 1_765_830_000, remote: false, grant: None };
    let server = ServerCard {
        cannot: None,
        wish,
        listening: Some("192.168.1.20:8443".to_string()),
        problem: None,
        invite: Some(invite),
        devices: vec![phone],
    };
    let looked = LookedAt { name: "Studio".to_string(), to: "192.168.1.30:8443".to_string(), check: "Q3JT-9XAA-B7KD-2MWE".to_string() };
    let link = LinkCard {
        cannot: None,
        link: Link::Live { to: "192.168.1.30:8443".to_string() },
        name: "Studio".to_string(),
        notes: vec!["That question is no longer the one waiting.".to_string()],
        looked: Some(looked),
        working: None,
    };
    Network { server, link }
}

/// As `sample_here`, with the remote-control card in its two other states,
/// which `--check` draws on the server's page: a code for a remote control
/// open while a phone already is one (so the card says whom it replaces),
/// and a phone paired with no code open. (`sample` is its third state:
/// no remote control yet.)
#[cfg(not(target_family = "wasm"))]
pub fn samples_of_the_remote() -> [Network; 2] {
    let here = sample_here();
    let phone = DeviceLine { id: "d2".to_string(), name: "Sam's phone".to_string(), paired: 1_765_800_000, seen: 1_765_830_000, remote: true, grant: Some(Grant::Control) };
    let mut paired = here.clone();
    paired.server.wish.pairing = None;
    paired.server.invite = None;
    paired.server.devices.push(phone);
    let mut open = paired.clone();
    open.server.wish = Wish { pairing: Some(1), pairing_as: Some(Grant::Watch), pairing_by_name: true, ..open.server.wish };
    open.server.invite = here.server.invite.map(|invite| Invited {
        link: "https://Sams-MacBook-Pro.local:8443/#pair=ABC234&pin=AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8".to_string(),
        address: "Sams-MacBook-Pro.local:8443".to_string(),
        grant: Some(Grant::Watch),
        named: true,
        ..invite
    });
    [open, paired]
}

/// As `sample`, but connected to no server: the instances shown run here, so
/// what only this machine shows of them is drawn too.
#[cfg(not(target_family = "wasm"))]
pub fn sample_here() -> Network {
    // (`..sample()`: every other field as `sample` has it.)
    Network { link: LinkCard::default(), ..sample() }
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use dry_core::ui::LANGUAGES;
    use super::*;
    use crate::store::Database;

    fn words(record: &Record, name: &str) -> String {
        record.words(name).to_string()
    }

    #[test]
    fn the_wish_is_built_in_until_a_tool_keeps_one() {
        let store = Database::in_memory();
        assert_eq!(wish(&store), Ok(Wish::default()));
        assert_eq!(switch(&store, true), Ok("the server is to listen on port 8443".into()));
        assert_eq!(pairing(&store, true, 100), Ok("a pairing code is to be shown".into()));
        assert_eq!(allow_starting(&store, true), Ok("paired devices may start instances".into()));
        assert_eq!(wish(&store), Ok(Wish { on: true, may_start: true, pairing: Some(100), ..Wish::default() }));
        assert_eq!(allow_answering(&store, false), Ok("only this machine answers an instance's questions".into()));
        assert_eq!(wish(&store).map(|wish| wish.may_answer), Ok(false));
        assert_eq!(switch(&store, false), Ok("the server is to stop".into()));
        assert_eq!(wish(&store).map(|wish| wish.pairing), Ok(None), "off closes pairing");
        assert_eq!(pairing(&store, true, 200), Ok("the server is to listen, and show a pairing code".into()));
        assert_eq!(wish(&store).map(|wish| (wish.on, wish.pairing)), Ok((true, Some(200))));
    }

    #[test]
    fn an_off_server_offers_to_turn_on_and_nothing_else() {
        let card = server_card(&ServerCard::default(), &LANGUAGES[0]);
        assert_eq!(words(&card, "state"), "Off: no other device can reach this one.");
        assert_eq!((words(&card, "start"), words(&card, "stop"), words(&card, "pair")), ("Turn on".into(), "".into(), "".into()));
        assert!(pairing_card(&ServerCard::default(), &LANGUAGES[0]).is_empty());
    }

    #[test]
    fn a_wish_kept_before_the_answering_switch_lets_devices_answer() {
        let old: Wish = serde_json::from_str(r#"{"on":true,"port":8443,"name":"dry","may_start":false,"pairing":null}"#).unwrap();
        assert!(old.may_answer);
    }

    #[test]
    fn a_wish_kept_before_the_sessions_switches_lets_devices_do_nothing_with_sessions() {
        let built_in = Wish::default();
        assert_eq!((built_in.may_see_sessions, built_in.may_type, built_in.may_open_sessions), (false, false, false), "all off until switched on");
        let old: Wish = serde_json::from_str(r#"{"on":true,"port":8443,"name":"dry","may_start":true,"may_answer":true,"pairing":null}"#).unwrap();
        assert_eq!((old.may_see_sessions, old.may_type, old.may_open_sessions), (false, false, false));
    }

    #[test]
    fn each_sessions_switch_is_written_by_its_own_tool_and_moves_no_other() {
        let store = Database::in_memory();
        let switches = |store: &Database| wish(store).map(|wish| (wish.may_see_sessions, wish.may_type, wish.may_open_sessions));
        assert_eq!(switches(&store), Ok((false, false, false)));
        assert_eq!(allow_seeing_sessions(&store, true), Ok("paired devices may see the sessions here, and what each program writes".into()));
        assert_eq!(switches(&store), Ok((true, false, false)));
        assert_eq!(allow_typing(&store, true), Ok("paired devices may type into the sessions here: a shell on this machine, as you, as powerful as SSH".into()));
        assert_eq!(switches(&store), Ok((true, true, false)));
        assert_eq!(allow_opening_sessions(&store, true), Ok("paired devices may open sessions here, of the kinds there are, in your home folder".into()));
        assert_eq!(switches(&store), Ok((true, true, true)));
        assert_eq!(allow_seeing_sessions(&store, false), Ok("paired devices do not see the sessions here".into()));
        assert_eq!(allow_typing(&store, false), Ok("only this machine types into the sessions here".into()));
        assert_eq!(switches(&store), Ok((false, false, true)));
        assert_eq!(allow_opening_sessions(&store, false), Ok("only this machine opens sessions here".into()));
        // The other switches were never touched.
        assert_eq!(wish(&store), Ok(Wish::default()));
    }

    #[test]
    fn the_card_says_plainly_what_typing_is_while_it_is_off_and_while_it_is_on() {
        let off = server_card(&sample().server, &LANGUAGES[0]);
        assert_eq!(words(&off, "seeing"), "Paired devices do not see the sessions here.");
        assert_eq!(words(&off, "typing"), "Only this machine types into the sessions here. Letting paired devices type gives each of them a shell on this machine, as you: as powerful as SSH.");
        assert_eq!(words(&off, "opening"), "Only this machine opens sessions here.");
        assert_eq!((words(&off, "see-yes"), words(&off, "type-yes"), words(&off, "open-yes")), ("Let them see sessions".into(), "Let them type, as you".into(), "Let them open sessions".into()));
        assert_eq!((words(&off, "see-no"), words(&off, "type-no"), words(&off, "open-no")), (String::new(), String::new(), String::new()));
        let mut all = sample().server;
        (all.wish.may_see_sessions, all.wish.may_type, all.wish.may_open_sessions) = (true, true, true);
        let on = server_card(&all, &LANGUAGES[0]);
        assert_eq!(words(&on, "seeing"), "They may see the sessions here: the list, and each terminal's screen as its program writes.");
        assert_eq!(words(&on, "typing"), "They may type into the sessions here. That is a shell on this machine, as you, from every paired device: as powerful as SSH.");
        assert_eq!(words(&on, "opening"), "They may open sessions here, of the kinds this app has, in your home folder.");
        assert_eq!((words(&on, "see-no"), words(&on, "type-no"), words(&on, "open-no")), ("Show sessions only here".into(), "Type only here".into(), "Open sessions only here".into()));
        assert_eq!((words(&on, "see-yes"), words(&on, "type-yes"), words(&on, "open-yes")), (String::new(), String::new(), String::new()));
    }

    #[test]
    fn the_server_card_offers_nothing_while_it_cannot_serve() {
        for card in [ServerCard::default(), ServerCard { cannot: Some(word::HOST_PAGE_NO_SERVER), wish: Wish { on: true, ..Wish::default() }, ..ServerCard::default() }] {
            let record = server_card(&card, &LANGUAGES[0]);
            for name in ["starting", "allow", "forbid", "answering", "answer-yes", "answer-no", "seeing", "see-yes", "see-no", "typing", "type-yes", "type-no", "opening", "open-yes", "open-no"] {
                assert_eq!(words(&record, name), "", "{name}");
            }
        }
    }

    #[test]
    fn a_listening_server_offers_both_switches_for_paired_devices() {
        let card = server_card(&sample().server, &LANGUAGES[0]);
        assert_eq!(words(&card, "allow"), "Let them start instances");
        assert_eq!(words(&card, "answer-no"), "Answer only here");
        let mut quiet = sample().server;
        quiet.wish.may_answer = false;
        let card = server_card(&quiet, &LANGUAGES[0]);
        assert_eq!(words(&card, "answering"), "Only this machine answers an instance's questions.");
        assert_eq!(words(&card, "answer-yes"), "Let them answer questions");
    }

    #[test]
    fn a_server_that_could_not_start_says_how_to_try_again() {
        let card = ServerCard { wish: Wish { on: true, ..Wish::default() }, problem: Some("Port taken.".into()), ..ServerCard::default() };
        assert_eq!(words(&server_card(&card, &LANGUAGES[0]), "state"), "It could not start: Port taken. Turn it off and on to try again.");
    }

    #[test]
    fn a_listening_server_shows_its_address_its_code_and_its_devices() {
        let network = sample();
        let card = server_card(&network.server, &LANGUAGES[0]);
        assert_eq!(words(&card, "state"), "On: devices on your home network reach it at 192.168.1.20:8443.");
        assert_eq!((words(&card, "stop"), words(&card, "pair")), ("Turn off".into(), "".into()), "pairing is already open");
        let pairing = pairing_card(&network.server, &LANGUAGES[0]);
        assert_eq!(words(&pairing[0], "code"), "Code: ABC-234");
        assert_eq!(words(&pairing[0], "check"), "Check words: K7Q2-M9XA-P4RT-W8ZN");
        assert!(words(&pairing[0], "link").starts_with("https://192.168.1.20:8443/#pair="));
        let devices = device_lines(&network.server, &LANGUAGES[0]);
        assert_eq!((devices[0].id.as_str(), words(&devices[0], "name")), ("d1", "Sam's phone".into()));
    }

    #[test]
    fn a_code_for_a_remote_control_keeps_its_grant_in_the_wish_and_an_ordinary_code_clears_it() {
        let store = Database::in_memory();
        assert_eq!(
            pairing_as(&store, Grant::Watch, true, 100),
            Ok("the server is to listen on your home network, and a code for a remote control is to be shown: the phone that scans it is let in so that it may watch, and changes nothing".into())
        );
        assert_eq!(wish(&store), Ok(Wish { on: true, pairing: Some(100), pairing_as: Some(Grant::Watch), pairing_by_name: true, ..Wish::default() }));
        assert_eq!(pairing_as(&store, Grant::Control, false, 200), Ok("a code for a remote control is to be shown: the phone that scans it is let in so that it may see and type, as you".into()));
        assert_eq!(wish(&store).map(|wish| (wish.pairing, wish.pairing_as, wish.pairing_by_name)), Ok((Some(200), Some(Grant::Control), false)));
        // An ordinary code after it carries nothing of the last one.
        pairing(&store, true, 300).unwrap();
        assert_eq!(wish(&store).map(|wish| (wish.pairing, wish.pairing_as, wish.pairing_by_name)), Ok((Some(300), None, false)));
        // Closed, and switched off: no grant waits for the next code.
        pairing_as(&store, Grant::Control, true, 400).unwrap();
        pairing(&store, false, 401).unwrap();
        assert_eq!(wish(&store).map(|wish| (wish.pairing, wish.pairing_as)), Ok((None, None)));
    }

    #[test]
    fn two_presses_within_one_second_are_two_codes_and_the_last_ones_grant() {
        let store = Database::in_memory();
        pairing_as(&store, Grant::Watch, true, 100).unwrap();
        pairing_as(&store, Grant::Control, true, 100).unwrap();
        // The host opens a new code when the time changes: it did.
        assert_eq!(wish(&store).map(|wish| (wish.pairing, wish.pairing_as)), Ok((Some(101), Some(Grant::Control))));
        pairing(&store, true, 100).unwrap();
        assert_eq!(wish(&store).map(|wish| (wish.pairing, wish.pairing_as)), Ok((Some(102), None)));
        // A press in a later second is kept at its own time.
        pairing_as(&store, Grant::Watch, true, 500).unwrap();
        assert_eq!(wish(&store).map(|wish| wish.pairing), Ok(Some(500)));
    }

    #[test]
    fn a_wish_kept_before_there_were_grants_asks_for_an_ordinary_pairing() {
        let old: Wish = serde_json::from_str(r#"{"on":true,"port":8443,"name":"dry","may_start":true,"may_answer":true,"pairing":100,"may_see_sessions":true,"may_type":true,"may_open_sessions":false}"#).unwrap();
        assert_eq!((old.pairing, old.pairing_as, old.pairing_by_name), (Some(100), None, false));
        let kept = serde_json::to_value(Wish { pairing_as: Some(Grant::Watch), ..Wish::default() }).unwrap();
        assert_eq!(kept["pairing_as"], "watch");
    }

    /// The words of a record, by name: those it has.
    fn said(record: &Record) -> Vec<(&str, &str)> {
        record.values.iter().map(|(name, words)| (name.as_str(), words.as_str())).collect()
    }

    const ABOUT: &str = "Scan a QR picture with your phone, and the phone is this Mac's remote control. One phone at a time.";
    const LISTENS: &str = "This Mac now listens on your home network, port 8443, on every interface, until you switch the server off.";

    #[test]
    fn with_no_remote_control_the_card_offers_the_two_buttons_each_with_its_sentence() {
        let card = sample().server;
        let remote = remote_card(&card, &LANGUAGES[0]);
        assert_eq!(
            said(&remote[0]),
            [
                ("about", ABOUT),
                ("watch-about", "Watch only: it sees and changes nothing."),
                ("control-about", "Remote control: it types as you. A shell is as powerful as SSH: whoever holds the unlocked phone can run anything you can."),
                ("watch", "Watch only"),
                ("control", "Remote control"),
                ("listens", LISTENS),
            ]
        );
        assert_eq!(remote[0].id, "remote");
        // An ordinary code is open in the sample: that is no remote control's.
        assert!(remote_code(&card, &LANGUAGES[0]).is_empty() && remote_phones(&card, &LANGUAGES[0]).is_empty());
        assert_eq!(pairing_card(&card, &LANGUAGES[0]).len(), 1);

        // While the server is off the card says what a press will do.
        let off = ServerCard::default();
        assert_eq!(words(&remote_card(&off, &LANGUAGES[0])[0], "listens"), "Either button switches the server on: this Mac then listens on your home network, port 8443, on every interface, until you switch the server off.");
        assert_eq!((words(&remote_card(&off, &LANGUAGES[0])[0], "watch"), words(&remote_card(&off, &LANGUAGES[0])[0], "control")), ("Watch only".into(), "Remote control".into()));
        // Switched on and not listening yet, or not able to: the server card says which.
        let starting = ServerCard { wish: Wish { on: true, ..Wish::default() }, ..ServerCard::default() };
        assert_eq!(words(&remote_card(&starting, &LANGUAGES[0])[0], "listens"), "");
        // Where this app cannot be a server there is no such card.
        assert!(remote_card(&ServerCard { cannot: Some(word::HOST_PAGE_NO_SERVER), ..ServerCard::default() }, &LANGUAGES[0]).is_empty());
    }

    #[test]
    fn while_a_code_is_open_the_card_shows_its_picture_until_when_and_whom_the_new_phone_replaces() {
        let [open, _] = samples_of_the_remote();
        let card = open.server;
        let code = remote_code(&card, &LANGUAGES[0]);
        let until = clock(1_765_830_300, &LANGUAGES[0]);
        assert_eq!(
            said(&code[0]),
            [
                ("link", "https://Sams-MacBook-Pro.local:8443/#pair=ABC234&pin=AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8"),
                ("code", "Code: ABC-234"),
                ("waiting", format!("Waiting for the phone until {until}: the code works once. The phone that scans it is let in so that it may watch, and changes nothing.").as_str()),
                ("replaces", "A new phone replaces Sam's phone: it stops working the moment the new one pairs."),
                ("certificate", "The phone's browser will warn once that it does not know this Mac: go on, that first time. After that, a warning means stop."),
                ("opened-as", "watch"),
                ("by-address", "Show the address instead"),
            ]
        );
        assert_eq!(until.len(), 5, "a time of day: {until}");
        // The two buttons are gone while it is open, and the ordinary
        // pairing card does not show a remote control's code.
        assert_eq!(said(&remote_card(&card, &LANGUAGES[0])[0]), [("about", ABOUT), ("listens", LISTENS)]);
        assert!(pairing_card(&card, &LANGUAGES[0]).is_empty());
        assert_eq!(words(&server_card(&card, &LANGUAGES[0]), "pair"), "Pair a device", "an ordinary pairing is still offered");
        // With no phone paired yet nobody is replaced; a link by the
        // address offers no other.
        let mut first = card.clone();
        first.devices.clear();
        first.invite = first.invite.map(|invite| Invited { named: false, grant: Some(Grant::Control), ..invite });
        let code = remote_code(&first, &LANGUAGES[0]);
        assert_eq!((words(&code[0], "replaces"), words(&code[0], "by-address"), words(&code[0], "opened-as")), (String::new(), String::new(), "control".into()));
        assert!(words(&code[0], "waiting").ends_with("is let in so that it may see and type, as you."));
        // The code was used, or ran out: the card of the code is gone.
        let mut used = card;
        used.invite = None;
        assert!(remote_code(&used, &LANGUAGES[0]).is_empty() && pairing_card(&used, &LANGUAGES[0]).is_empty());
        assert_eq!(words(&remote_card(&used, &LANGUAGES[0])[0], "watch"), "New phone: watch only");
    }

    #[test]
    fn with_a_phone_paired_the_card_says_its_name_what_it_may_do_and_offers_to_change_and_revoke_it() {
        let [_, paired] = samples_of_the_remote();
        let card = paired.server;
        let phones = remote_phones(&card, &LANGUAGES[0]);
        assert_eq!(phones.len(), 1);
        assert_eq!(phones[0].id, "d2", "its id is the device's, which the buttons name");
        assert_eq!(said(&phones[0]), [("name", "Sam's phone"), ("may", "Your remote control: it may see and type, as you."), ("to-watch", "Make it watch only")]);
        // The two buttons pair a new phone, in its place.
        let remote = remote_card(&card, &LANGUAGES[0]);
        assert_eq!((words(&remote[0], "watch"), words(&remote[0], "control")), ("New phone: watch only".into(), "New phone: remote control".into()));
        assert!(remote_code(&card, &LANGUAGES[0]).is_empty());
        // One that watches is offered the other change.
        let mut watching = card.clone();
        watching.devices[1].grant = Some(Grant::Watch);
        assert_eq!(said(&remote_phones(&watching, &LANGUAGES[0])[0]), [("name", "Sam's phone"), ("may", "Your remote control: it may watch, and changes nothing."), ("to-control", "Make it the remote control")]);
        // The list of devices marks it, and leaves an ordinary one as it was.
        let lines = device_lines(&card, &LANGUAGES[0]);
        assert!(!words(&lines[0], "paired").contains("remote control"), "{}", words(&lines[0], "paired"));
        assert!(words(&lines[1], "paired").ends_with(" Your remote control: it may see and type, as you."), "{}", words(&lines[1], "paired"));
    }

    #[test]
    fn a_used_code_says_so_and_offers_a_new_one() {
        let mut card = sample().server;
        card.invite = None;
        let pairing = pairing_card(&card, &LANGUAGES[0]);
        assert!(words(&pairing[0], "code").starts_with("No code is open"));
        assert_eq!(words(&pairing[0], "again"), "Pair a device again");
    }

    #[test]
    fn each_state_of_the_link_is_said_plainly() {
        let said = |link: Link| {
            let card = LinkCard { cannot: None, link, name: "Studio".into(), notes: Vec::new(), looked: None, working: None };
            connection_card(&card, &LANGUAGES[0]).first().map(|record| words(record, "state")).unwrap_or_default()
        };
        let to = || "192.168.1.30:8443".to_string();
        assert_eq!(said(Link::Here), "");
        assert_eq!(said(Link::Connecting { to: to() }), "Connecting to 192.168.1.30:8443.");
        assert!(said(Link::Live { to: to() }).starts_with("Connected to Studio at 192.168.1.30:8443"));
        assert!(said(Link::Lost { to: to(), why: "No answer.".into() }).ends_with("No answer. It is tried again by itself."));
        assert!(said(Link::Removed { to: to() }).contains("removed this device"));
    }

    /// While a press waits on another machine, the card says so, whatever
    /// the link was before; then it says how the link stands again.
    #[test]
    fn the_connection_card_says_what_a_press_is_doing_while_it_runs() {
        let working = LinkCard { working: Some(word::PAIRING_CONNECTING), ..link_card(Link::Here) };
        assert_eq!(connection_card(&working, &LANGUAGES[0]).first().map(|record| words(record, "state")), Some("Connecting…".to_string()));
        assert!(connection_card(&link_card(Link::Here), &LANGUAGES[0]).is_empty());
    }

    fn link_card(link: Link) -> LinkCard {
        LinkCard { cannot: None, link, name: "Studio".into(), notes: Vec::new(), looked: None, working: None }
    }

    #[test]
    fn the_instances_run_on_this_machine_until_it_connects() {
        let here = starting(&link_card(Link::Here), true, true, &LANGUAGES[0]);
        assert_eq!(words(&here, "here"), "Agents at work on this machine, each in a folder of its own or one of yours.");
        assert_eq!(words(&here, "hint"), "Start one, open it, and tell it what to do.");
        // Its folder can be chosen here, so the form starts it, not the button alone.
        assert_eq!(words(&here, "new"), "");
        let form = new_instance(&link_card(Link::Here), true, &LANGUAGES[0]);
        assert!(words(&form[0], "about").contains("a command it runs in the terminal can reach further, and asks you first"));
        assert!(new_instance(&link_card(Link::Here), false, &LANGUAGES[0]).is_empty(), "none may be started");
    }

    #[test]
    fn connected_the_instances_are_said_to_run_on_the_server() {
        let live = starting(&link_card(Link::Live { to: "192.168.1.30:8443".into() }), true, false, &LANGUAGES[0]);
        assert_eq!(words(&live, "here"), "Agents at work on Studio, each in a folder there.");
        // Started with the button alone: no folder is chosen from here.
        assert_eq!(words(&live, "new"), "+ New instance");
        assert_eq!(words(&live, "no-folder"), "It gets a new folder of its own: another can be chosen only on Studio itself.");
        assert!(new_instance(&link_card(Link::Live { to: "192.168.1.30:8443".into() }), true, &LANGUAGES[0]).is_empty());
        assert_eq!(words(&live, "hint"), "", "instances are shown, so nothing is hinted");
    }

    #[test]
    fn a_server_that_does_not_allow_starting_is_not_said_to() {
        let steer_only = starting(&link_card(Link::Live { to: "192.168.1.30:8443".into() }), false, true, &LANGUAGES[0]);
        assert_eq!(words(&steer_only, "hint"), "Studio lets this device steer its instances, not start them.");
        assert_eq!(words(&steer_only, "new"), "", "no button");
    }

    #[test]
    fn a_phone_not_connected_offers_no_new_instance() {
        let phone = starting_where(&link_card(Link::Here), false, true, Some(word::HOST_PHONE_NO_INSTANCE), &LANGUAGES[0]);
        assert_eq!(words(&phone, "hint"), "On a phone, instances run on a server: connect to one to start them.");
        assert_eq!(words(&phone, "new"), "");
    }

    #[test]
    fn a_device_its_server_removed_is_not_invited_to_start_one() {
        let removed = starting(&link_card(Link::Removed { to: "192.168.1.30:8443".into() }), false, true, &LANGUAGES[0]);
        assert_eq!(words(&removed, "here"), "192.168.1.30:8443 removed this device, so its agents are not shown here.");
        assert_eq!(words(&removed, "hint"), "");
        assert_eq!(words(&removed, "new"), "");
    }

    #[test]
    fn the_connect_boxes_name_what_they_do_and_a_looked_server_asks_for_its_code() {
        let here = LinkCard { cannot: None, ..LinkCard::default() };
        assert_eq!(words(&connect_card(&here, &LANGUAGES[0])[0], "title"), "Connect to a server");
        assert!(looked_card(&here, &LANGUAGES[0]).is_empty());
        let connected = sample().link;
        assert_eq!(words(&connect_card(&connected, &LANGUAGES[0])[0], "title"), "Connect to another server");
        assert!(words(&looked_card(&connected, &LANGUAGES[0])[0], "check").ends_with("Q3JT-9XAA-B7KD-2MWE"));
        let browser = LinkCard { cannot: Some(word::HOST_PAGE_NO_SERVER), ..LinkCard::default() };
        assert!(connect_card(&browser, &LANGUAGES[0]).is_empty());
        assert_eq!(words(&asking_there(&here, &LANGUAGES[0])[0], "shell"), "+ shell there");
        assert!(asking_there(&browser, &LANGUAGES[0]).is_empty(), "nothing is asked of a server where none can be reached");
        assert_eq!(words(&connection_card(&browser, &LANGUAGES[0])[0], "state"), LANGUAGES[0].say(word::HOST_PAGE_NO_SERVER));
    }
}
