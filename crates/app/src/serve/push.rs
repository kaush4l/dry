//! Notices sent to a paired device whose page is closed: what `alerts.rs`
//! shows on this machine, sent through the browser's own push service.
//!
//! ```text
//!   a page ── POST /v1/push ──► server/push.json   its address, by the device's id ──► the host looks, and has a stand to hold the next against
//!   the host looks ──► Pushes::look ──► alerts::news(before, now) ──► what waits for each device ──► its thread: sealed ──► its browser's service
//!                                       alerts::moved_on ──► no longer so: waits no more                  ├── the service says it is gone ──► forgotten
//!                                                                                                         └── not reached, or busy ──► again later, for a day
//!   a device is removed ──► devices.rs ──► keep_only: its address goes with it
//! ```
//!
//! Each device has a thread of its own while something waits for it: a slow
//! one holds up no other, and what is told of one instance comes in order.
//!
//! The service that carries a notice (Apple's, Google's, Mozilla's,
//! Microsoft's) cannot read it: it is sealed with the browser's own key (RFC
//! 8291). It learns that this server sent something, when, and to which
//! browser. The server signs with a key of its own (RFC 8292), which names
//! nobody.
//!
//! Only those services are ever sent to (`SERVICES`): a device gives the
//! address, and must not have this machine call any other.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as URL;
use dry_core::Preferences;
use dry_core::instances::Instances;
use dry_core::remote::PushTo;
use dry_core::ui::{LANGUAGES, Language};
use dry_server::Device;
use ring::rand::{SecureRandom, SystemRandom};
use ring::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair};
use ring::{aead, agreement, hmac};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::alerts::{self, Alert, Standing};
use crate::instances::kept::Kept;
use crate::state;
use crate::store::Store;
use crate::store::shelf::Shelf;
use crate::tools::seconds_now;

/// The addresses, and the key the notices are signed with: private.
const PUSH: &str = "server/push.json";

/// The services of the browsers there are: an address is on one of these hosts, or on one under it.
const SERVICES: &[&str] = &["push.apple.com", "fcm.googleapis.com", "push.services.mozilla.com", "notify.windows.com"];

/// How long a service keeps a notice for a device that is off, in seconds; and as long is one tried that no service took.
const KEPT_FOR: u64 = 86_400;

/// The longest that is waited before the next try.
const MOST_WAIT: Duration = Duration::from_secs(60);

/// How long a signature is good for, in seconds (at most a day).
const SIGNED_FOR: u64 = 12 * 60 * 60;

/// The most letters of a notice's text: what a lock screen shows, and far below what a service takes.
const MOST_TEXT: usize = 240;

/// One writer at a time in this program.
static AT_IT: Mutex<()> = Mutex::new(());

#[derive(Clone, Default, Serialize, Deserialize)]
struct Addresses {
    /// PKCS#8, base64url.
    key: String,
    /// By the device's id.
    to: BTreeMap<String, PushTo>,
}

fn read(store: &dyn Store) -> Result<Addresses, String> {
    match store.read_bytes(PUSH)? {
        Some(bytes) => serde_json::from_slice(&bytes).map_err(|problem| format!("{PUSH}: {problem}")),
        None => Ok(Addresses::default()),
    }
}

fn write(store: &dyn Store, kept: &Addresses) -> Result<(), String> {
    store.write_private(PUSH, &serde_json::to_vec(kept).map_err(|problem| problem.to_string())?)
}

/// The public key a browser takes the notices by; made the first time.
pub fn key(store: &dyn Store) -> Result<String, String> {
    let _at_it = AT_IT.lock().unwrap_or_else(PoisonError::into_inner);
    let mut kept = read(store)?;
    if kept.key.is_empty() {
        let made = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &SystemRandom::new()).map_err(|_| "no key could be made")?;
        kept.key = URL.encode(made.as_ref());
        write(store, &kept)?;
    }
    Ok(URL.encode(signer(&kept.key)?.public_key().as_ref()))
}

/// Send to `device` there from now on, or nowhere.
pub fn keep(store: &dyn Store, device: &str, to: Option<PushTo>) -> Result<(), String> {
    if let Some(to) = &to {
        service(&to.endpoint)?;
        opened(to)?;
    }
    let _at_it = AT_IT.lock().unwrap_or_else(PoisonError::into_inner);
    let mut kept = read(store)?;
    // (One browser has one address: paired again, it is another device's no more. Its key and secret show that it is that browser.)
    if let Some(to) = &to
        && kept.to.iter().any(|(id, known)| id != device && known.endpoint == to.endpoint && known != to)
    {
        return Err("Another device takes its notices at that address.".into());
    }
    kept.to.retain(|id, known| id != device && to.as_ref() != Some(known));
    if let Some(to) = to {
        kept.to.insert(device.to_string(), to);
    }
    write(store, &kept)
}

/// The devices there are now: the address of any other is forgotten.
pub fn keep_only(store: &dyn Store, devices: &[Device]) -> Result<(), String> {
    let _at_it = AT_IT.lock().unwrap_or_else(PoisonError::into_inner);
    let mut kept = read(store)?;
    let before = kept.to.len();
    kept.to.retain(|id, _| devices.iter().any(|device| device.id == *id));
    if kept.to.len() == before { Ok(()) } else { write(store, &kept) }
}

/// The origin of a service's address, `https://web.push.apple.com`; refused when it is no service's.
fn service(endpoint: &str) -> Result<String, String> {
    let refused = || "That is not the address of a browser's push service.".to_string();
    let host = endpoint.strip_prefix("https://").and_then(|rest| rest.split('/').next()).ok_or_else(refused)?;
    let is_one = SERVICES.iter().any(|service| host == *service || host.strip_suffix(service).is_some_and(|under| under.ends_with('.')));
    let is_plain = host.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-'));
    if is_one && is_plain && endpoint.len() < 2048 { Ok(format!("https://{host}")) } else { Err(refused()) }
}

/// A browser's key and secret, as bytes.
fn opened(to: &PushTo) -> Result<(Vec<u8>, Vec<u8>), String> {
    let bytes = |text: &str| URL.decode(text.trim_end_matches('=')).map_err(|_| "The browser's key does not read.".to_string());
    let (key, secret) = (bytes(&to.p256dh)?, bytes(&to.auth)?);
    if key.len() == 65 && key[0] == 4 && secret.len() == 16 { Ok((key, secret)) } else { Err("The browser's key is not one that notices are sealed with.".to_string()) }
}

fn signer(key: &str) -> Result<EcdsaKeyPair, String> {
    let key = URL.decode(key).map_err(|_| format!("{PUSH}: its key does not read"))?;
    EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &key, &SystemRandom::new()).map_err(|_| format!("{PUSH}: its key does not read"))
}

/// What tells the service who sends: a signature for that service alone, good for some hours.
fn signed(key: &str, origin: &str, now: u64) -> Result<String, String> {
    let signer = signer(key)?;
    // (`sub`: whom a service may write to. Nobody's address is given out for it.)
    let claims = json!({ "aud": origin, "exp": now + SIGNED_FOR, "sub": "https://example.com" });
    let words = format!("{}.{}", URL.encode(r#"{"typ":"JWT","alg":"ES256"}"#), URL.encode(claims.to_string()));
    let mark = signer.sign(&SystemRandom::new(), words.as_bytes()).map_err(|_| "a notice could not be signed")?;
    Ok(format!("vapid t={words}.{}, k={}", URL.encode(mark.as_ref()), URL.encode(signer.public_key().as_ref())))
}

/// `text` so that only this browser reads it (RFC 8291).
fn sealed(to: &PushTo, text: &[u8]) -> Result<Vec<u8>, String> {
    let failed = |_| "a notice could not be sealed".to_string();
    let (theirs, secret) = opened(to)?;
    let random = SystemRandom::new();
    let mut salt = [0; 16];
    random.fill(&mut salt).map_err(failed)?;
    let own = agreement::EphemeralPrivateKey::generate(&agreement::ECDH_P256, &random).map_err(failed)?;
    let public = own.compute_public_key().map_err(failed)?;
    let shared = agreement::agree_ephemeral(own, &agreement::UnparsedPublicKey::new(&agreement::ECDH_P256, &theirs), |shared| shared.to_vec()).map_err(failed)?;
    sealed_with(&shared, public.as_ref(), &theirs, &secret, &salt, text)
}

fn sealed_with(shared: &[u8], own: &[u8], theirs: &[u8], secret: &[u8], salt: &[u8; 16], text: &[u8]) -> Result<Vec<u8>, String> {
    let mix = |key: &[u8], parts: &[&[u8]]| {
        let mut mixed = hmac::Context::with_key(&hmac::Key::new(hmac::HMAC_SHA256, key));
        parts.iter().for_each(|part| mixed.update(part));
        mixed.sign()
    };
    let first = mix(secret, &[shared]);
    let second = mix(first.as_ref(), &[b"WebPush: info\0", theirs, own, &[1]]);
    let root = mix(salt, &[second.as_ref()]);
    let key = mix(root.as_ref(), &[b"Content-Encoding: aes128gcm\0", &[1]]);
    let nonce = mix(root.as_ref(), &[b"Content-Encoding: nonce\0", &[1]]);
    let failed = |_| "a notice could not be sealed".to_string();
    let key = aead::LessSafeKey::new(aead::UnboundKey::new(&aead::AES_128_GCM, &key.as_ref()[..16]).map_err(failed)?);
    let nonce = aead::Nonce::try_assume_unique_for_key(&nonce.as_ref()[..12]).map_err(failed)?;
    // (The 2: this is the last piece, and the only one.)
    let mut body = [text, &[2]].concat();
    key.seal_in_place_append_tag(nonce, aead::Aad::empty(), &mut body).map_err(failed)?;
    Ok([salt.as_slice(), &4096_u32.to_be_bytes(), &[own.len() as u8], own, &body].concat())
}

/// What the page's `sw.js` shows.
fn words(alert: &Alert) -> String {
    let short: String = alert.body.chars().take(MOST_TEXT).collect();
    let body = if short.len() < alert.body.len() { format!("{short}…") } else { short };
    json!({ "id": alert.id, "title": alert.title, "body": body }).to_string()
}

/// What became of one notice.
#[derive(Debug, PartialEq)]
enum Came {
    Taken,
    /// Nobody is at that address any more.
    Gone,
    /// The service was not reached, or has too much to do: why.
    Later(String),
    /// It takes no such notice, now or later: why.
    Never(String),
}

/// How a notice leaves this machine.
trait Carrier: Send + Sync {
    fn carry(&self, key: &str, to: &PushTo, words: &str) -> Came;
    /// How long is waited before the next try, after so many that came to nothing.
    fn wait(&self, tries: u32) -> Duration {
        Duration::from_secs(1 << tries.min(10)).min(MOST_WAIT)
    }
}

/// What is still to be sent, by the device: of each instance and mission the newest. A device is in it as long as a
/// thread sends for it.
#[derive(Default)]
struct Waiting(Mutex<BTreeMap<String, Vec<Alert>>>);

impl Waiting {
    fn all(&self) -> MutexGuard<'_, BTreeMap<String, Vec<Alert>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether nobody sends for this device yet.
    fn add(&self, device: &str, alerts: &[Alert]) -> bool {
        let mut all = self.all();
        let is_first = !all.contains_key(device);
        let waits = all.entry(device.to_string()).or_default();
        waits.retain(|old| alerts.iter().all(|new| new.id != old.id));
        waits.extend_from_slice(alerts);
        is_first
    }

    /// None: nothing waits, and whoever sends for this device ends.
    fn next(&self, device: &str) -> Option<Alert> {
        let mut all = self.all();
        let next = all.get(device).and_then(|waits| waits.first().cloned());
        if next.is_none() {
            all.remove(device);
        }
        next
    }

    /// (Only this very one: a newer of the same instance may have come while it was sent.)
    fn is_over(&self, device: &str, alert: &Alert) {
        self.all().entry(device.to_string()).or_default().retain(|one| one != alert);
    }

    fn forget(&self, ids: &[String]) {
        self.all().values_mut().for_each(|waits| waits.retain(|alert| !ids.contains(&alert.id)));
    }

    fn is_gone(&self, device: &str) {
        self.all().remove(device);
    }
}

/// How all stood at the last look, to see what is new, and what waits to be sent.
pub struct Pushes {
    before: Option<Vec<Standing>>,
    waiting: Arc<Waiting>,
    carrier: Arc<dyn Carrier>,
}

impl Default for Pushes {
    fn default() -> Pushes {
        Pushes::by(Arc::new(TheirServices(super::web_fetch::agent(false))))
    }
}

impl Pushes {
    fn by(carrier: Arc<dyn Carrier>) -> Pushes {
        Pushes { before: None, waiting: Arc::default(), carrier }
    }

    /// The host has looked: send what the person should know.
    pub fn look(&mut self, store: &dyn Store, shelf: &Arc<dyn Shelf>) {
        // (Most have no such device, and nothing is read for them but this.)
        let Ok(kept) = read(store) else { return };
        if kept.to.is_empty() {
            self.before = None;
            return;
        }
        let instances = Kept::new(store).list();
        let now: Vec<Standing> = instances.iter().map(Standing::from).chain(alerts::of_missions(store)).collect();
        let alerts = self.before.as_ref().map(|before| {
            self.waiting.forget(&alerts::moved_on(before, &now));
            alerts::news(before, &now, language(store))
        });
        self.before = Some(now);
        for device in kept.to.keys().filter(|_| alerts.as_ref().is_some_and(|alerts| !alerts.is_empty())) {
            if self.waiting.add(device, alerts.as_deref().unwrap_or_default()) {
                let sender = Sender { device: device.clone(), waiting: Arc::downgrade(&self.waiting), shelf: Arc::clone(shelf), carrier: Arc::clone(&self.carrier) };
                std::thread::spawn(move || sender.send());
            }
        }
    }
}

fn language(store: &dyn Store) -> &'static Language {
    let preferences: Preferences = state::read_or_new(store, state::PREFERENCES);
    preferences.look.language.as_deref().and_then(Language::named).unwrap_or(&LANGUAGES[0])
}

/// Who sends to one device, while something waits for it.
struct Sender {
    device: String,
    // (`Weak`: the host that looked may be gone, and nothing more is sent for it.)
    waiting: Weak<Waiting>,
    shelf: Arc<dyn Shelf>,
    carrier: Arc<dyn Carrier>,
}

impl Sender {
    fn send(&self) {
        let (mut tries, mut since) = (0, Instant::now());
        while let Some(waiting) = self.waiting.upgrade() {
            let Some(alert) = waiting.next(&self.device) else { return };
            let failed = match self.one(&alert) {
                Came::Taken => None,
                Came::Gone => return waiting.is_gone(&self.device),
                Came::Later(problem) if since.elapsed().as_secs() < KEPT_FOR => {
                    if tries == 0 {
                        crate::report(&format!("a notice was not sent to {} yet: {problem}", self.device));
                    }
                    tries += 1;
                    drop(waiting);
                    std::thread::sleep(self.carrier.wait(tries));
                    continue;
                }
                Came::Later(problem) | Came::Never(problem) => Some(problem),
            };
            if let Some(problem) = failed {
                crate::report(&format!("a notice was not sent to {}: {problem}", self.device));
            }
            waiting.is_over(&self.device, &alert);
            (tries, since) = (0, Instant::now());
        }
    }

    /// Where it goes is read each time: the device may be gone meanwhile, or have another address.
    fn one(&self, alert: &Alert) -> Came {
        let read = || -> Result<Option<(String, PushTo)>, String> {
            let store = self.shelf.open()?;
            // (A list that cannot be read is not an empty one: nothing is sent, and nothing forgotten.)
            let is_there = super::devices::read(store.as_ref())?.iter().any(|one| one.id == self.device);
            let mut kept = read(store.as_ref())?;
            Ok(kept.to.remove(&self.device).filter(|_| is_there).map(|to| (kept.key, to)))
        };
        let (key, to) = match read() {
            Ok(Some(found)) => found,
            Ok(None) => {
                let _ = self.shelf.open().and_then(|store| keep(store.as_ref(), &self.device, None));
                return Came::Gone;
            }
            Err(problem) => return Came::Later(problem),
        };
        let came = self.carrier.carry(&key, &to, &words(alert));
        if came == Came::Gone {
            return self.forget(&to);
        }
        came
    }

    /// Forget an address that is no good. Where the device gave another meanwhile, that one is tried.
    fn forget(&self, to: &PushTo) -> Came {
        let forget = || -> Result<Came, String> {
            let store = self.shelf.open()?;
            if read(store.as_ref())?.to.get(&self.device).is_some_and(|now| now != to) {
                return Ok(Came::Later("it has another address now".into()));
            }
            keep(store.as_ref(), &self.device, None).map(|()| Came::Gone)
        };
        forget().unwrap_or_else(Came::Never)
    }
}

/// The services of the browsers, asked over the network.
struct TheirServices(ureq::Agent);

impl Carrier for TheirServices {
    fn carry(&self, key: &str, to: &PushTo, words: &str) -> Came {
        let made = service(&to.endpoint).and_then(|origin| Ok((sealed(to, words.as_bytes())?, signed(key, &origin, seconds_now())?, origin)));
        let (body, signature, origin) = match made {
            Ok(made) => made,
            Err(problem) => return Came::Never(problem),
        };
        let asked = self.0.post(&to.endpoint).header("authorization", signature).header("content-encoding", "aes128gcm").header("content-type", "application/octet-stream");
        let asked = asked.header("ttl", KEPT_FOR.to_string()).header("urgency", "high").config().timeout_global(Some(Duration::from_secs(30))).build();
        match asked.send(&body[..]) {
            Ok(answer) => of_status(answer.status().as_u16(), &origin),
            Err(problem) => Came::Later(problem.to_string()),
        }
    }
}

/// (What the service says beside it may name the address, which is a secret.)
fn of_status(status: u16, origin: &str) -> Came {
    let said = || format!("{origin} answered {status}");
    match status {
        200..=299 => Came::Taken,
        404 | 410 => Came::Gone,
        408 | 429 | 500..=599 => Came::Later(said()),
        _ => Came::Never(said()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(text: &str) -> Vec<u8> {
        URL.decode(text).unwrap()
    }

    /// The example of RFC 8291, appendix A.
    #[test]
    fn a_notice_is_sealed_as_the_standard_has_it() {
        let own = bytes("BP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A8");
        let theirs = bytes("BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4");
        let salt = bytes("DGv6ra1nlYgDCS1FRnbzlw").try_into().unwrap();
        let made = sealed_with(&bytes("kyrL1jIIOHEzg3sM2ZWRHDRB62YACZhhSlknJ672kSs"), &own, &theirs, &bytes("BTBZMqHH6r4Tts7J_aSIgg"), &salt, b"When I grow up, I want to be a watermelon").unwrap();
        assert_eq!(URL.encode(made), "DGv6ra1nlYgDCS1FRnbzlwAAEABBBP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A_yl95bQpu6cVPTpK4Mqgkf1CXztLVBSt2Ks3oZwbuwXPXLWyouBWLVWGNWQexSgSxsj_Qulcy4a-fN");
    }

    #[test]
    fn only_a_browsers_service_is_sent_to() {
        assert_eq!(service("https://web.push.apple.com/abc").unwrap(), "https://web.push.apple.com");
        assert!(service("https://fcm.googleapis.com/fcm/send/x").is_ok());
        for other in ["http://web.push.apple.com/a", "https://127.0.0.1/a", "https://evilpush.apple.com.example/a", "https://xpush.apple.com/a", "https://me@web.push.apple.com/a", "https://web.push.apple.com:22/a", "https://192.168.1.1/push.apple.com"] {
            assert!(service(other).is_err(), "{other}");
        }
    }

    #[test]
    fn one_browser_has_one_address_and_the_key_stays_the_same() {
        let store = crate::store::Database::in_memory();
        let to = PushTo { endpoint: "https://web.push.apple.com/a".into(), p256dh: "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4".into(), auth: "BTBZMqHH6r4Tts7J_aSIgg".into() };
        let first = key(&store).unwrap();
        keep(&store, "d1", Some(to.clone())).unwrap();
        keep(&store, "d2", Some(to.clone())).unwrap();
        assert_eq!(read(&store).unwrap().to.keys().collect::<Vec<_>>(), ["d2"]);
        assert_eq!(key(&store).unwrap(), first);
        let another = PushTo { auth: URL.encode([7; 16]), ..to.clone() };
        assert!(keep(&store, "d1", Some(another)).is_err(), "whoever knows the address alone does not take it");
        assert_eq!(read(&store).unwrap().to.keys().collect::<Vec<_>>(), ["d2"]);
        assert!(keep(&store, "d3", Some(PushTo { p256dh: "AAAA".into(), ..to })).is_err());
        keep(&store, "d2", None).unwrap();
        assert!(read(&store).unwrap().to.is_empty());
    }

    #[test]
    fn a_long_text_is_cut_and_says_so() {
        let said = words(&Alert { id: "i1".into(), title: "t".into(), body: "é".repeat(500) });
        assert!(said.contains('…') && said.len() < 700);
    }

    #[test]
    fn a_signature_names_the_service_and_nobody_else() {
        let store = crate::store::Database::in_memory();
        let public = key(&store).unwrap();
        let said = signed(&read(&store).unwrap().key, "https://web.push.apple.com", 1000).unwrap();
        assert!(said.ends_with(&format!("k={public}")));
        let claims = String::from_utf8(bytes(said.split('.').nth(1).unwrap())).unwrap();
        assert_eq!(claims, r#"{"aud":"https://web.push.apple.com","exp":44200,"sub":"https://example.com"}"#);
    }

    use crate::store::shelf::InMemory;

    /// A service that answers as it is told, one answer after the other and then `Taken`, and takes so long for each device.
    #[derive(Default)]
    struct StandIn {
        answers: Mutex<std::collections::VecDeque<Came>>,
        slow: Option<String>,
        /// Whose, and the title.
        got: Mutex<Vec<(String, String)>>,
    }

    impl Carrier for StandIn {
        fn carry(&self, _: &str, to: &PushTo, words: &str) -> Came {
            let device = to.endpoint.rsplit('/').next().unwrap().to_string();
            if self.slow.as_ref() == Some(&device) {
                std::thread::sleep(Duration::from_millis(400));
            }
            let came = self.answers.lock().unwrap().pop_front().unwrap_or(Came::Taken);
            let title = serde_json::from_str::<serde_json::Value>(words).unwrap()["title"].as_str().unwrap().to_string();
            self.got.lock().unwrap().push((device, title));
            came
        }
        fn wait(&self, _: u32) -> Duration {
            Duration::from_millis(20)
        }
    }

    /// A state with these devices, each with an address, and the instance `helper-1`.
    struct Trial {
        shelf: Arc<dyn Shelf>,
        pushes: Pushes,
        service: Arc<StandIn>,
    }

    impl Trial {
        fn new(devices: &[&str], service: StandIn) -> Trial {
            let shelf: Arc<dyn Shelf> = Arc::new(InMemory::new());
            let store = shelf.open().unwrap();
            store.write_bytes("models/local.md", b"Here.\n\n## endpoint\n- api: chat\n- address: http://127.0.0.1:8873/v1\n- model: small\n").unwrap();
            let listed: Vec<_> = devices.iter().map(|id| json!({ "id": id, "name": id, "hash": id, "paired": 1, "seen": 1 })).collect();
            store.write_bytes(super::super::devices::DEVICES, &serde_json::to_vec(&listed).unwrap()).unwrap();
            for id in devices {
                keep(store.as_ref(), id, Some(address(id))).unwrap();
            }
            crate::instances::start(store.as_ref(), crate::instances::ENGINE, None, &crate::host::offered()).unwrap();
            drop(store);
            let service = Arc::new(service);
            Trial { shelf, pushes: Pushes::by(service.clone()), service }
        }

        /// The host looks, with this done before.
        fn look(&mut self, before: impl FnOnce(&dyn Store)) {
            let store = self.shelf.open().unwrap();
            before(store.as_ref());
            self.pushes.look(store.as_ref(), &self.shelf);
        }

        /// The instance is told something, and what came back failed.
        fn fails(&mut self, why: &str) {
            self.look(|store| crate::instances::steer(store, "helper-1", crate::instances::Steer::Say("Go on.".into()), &crate::host::offered()).map(drop).unwrap());
            self.look(|store| {
                let one = crate::instances::read(store, "helper-1").unwrap();
                let want = crate::instances::jobs(&[one], &[]).start.remove(0).waits_for;
                crate::instances::heard(store, "helper-1", &want, Err(why.into())).unwrap();
            });
        }

        fn got(&self, count: usize) -> Vec<(String, String)> {
            let until = Instant::now() + Duration::from_secs(5);
            while self.service.got.lock().unwrap().len() < count && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(5));
            }
            // (And no more than those.)
            std::thread::sleep(Duration::from_millis(80));
            self.service.got.lock().unwrap().clone()
        }

        fn addresses(&self) -> Vec<String> {
            read(self.shelf.open().unwrap().as_ref()).unwrap().to.into_keys().collect()
        }
    }

    fn address(id: &str) -> PushTo {
        PushTo { endpoint: format!("https://web.push.apple.com/{id}"), p256dh: "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4".into(), auth: "BTBZMqHH6r4Tts7J_aSIgg".into() }
    }

    #[test]
    fn a_notice_that_no_service_took_is_sent_again_until_one_does() {
        let answers = Mutex::new([Came::Later("no network".into()), of_status(503, "https://a"), of_status(429, "https://a")].into());
        let mut trial = Trial::new(&["d1"], StandIn { answers, ..StandIn::default() });
        trial.look(|_| {});
        trial.fails("down");
        assert_eq!(trial.got(4), vec![("d1".to_string(), "helper 1 failed".to_string()); 4]);
        assert_eq!(trial.addresses(), ["d1"]);
    }

    #[test]
    fn what_is_so_no_longer_is_not_sent_late() {
        let answers = Mutex::new((0..1000).map(|_| Came::Later("no network".into())).collect());
        let mut trial = Trial::new(&["d1"], StandIn { answers, ..StandIn::default() });
        trial.look(|_| {});
        trial.fails("down");
        trial.got(1);
        trial.look(|store| crate::instances::steer(store, "helper-1", crate::instances::Steer::Say("Again.".into()), &crate::host::offered()).map(drop).unwrap());
        trial.got(0);
        let tried = trial.service.got.lock().unwrap().len();
        assert_eq!(trial.got(0).len(), tried, "it works again, so nobody is told that it failed");
        assert!(trial.pushes.waiting.all().is_empty(), "and whoever sent it is gone");
    }

    #[test]
    fn an_address_nobody_is_at_is_forgotten_and_one_refused_is_not_tried_again() {
        let mut trial = Trial::new(&["d1"], StandIn { answers: Mutex::new([of_status(400, "https://a"), of_status(410, "https://a")].into()), ..StandIn::default() });
        trial.look(|_| {});
        trial.fails("down");
        assert_eq!((trial.got(1).len(), trial.addresses()), (1, vec!["d1".to_string()]));
        trial.fails("down again");
        assert_eq!((trial.got(2).len(), trial.addresses()), (2, vec![]));
    }

    #[test]
    fn a_slow_device_holds_up_no_other_and_the_last_word_comes_last() {
        let mut trial = Trial::new(&["d1", "d2"], StandIn { slow: Some("d1".into()), ..StandIn::default() });
        trial.look(|_| {});
        trial.fails("one");
        trial.fails("two");
        let got = trial.got(3);
        assert_eq!((got[0].0.as_str(), got.last().unwrap().0.as_str()), ("d2", "d1"), "{got:?}");
    }

    #[test]
    fn a_list_of_devices_that_does_not_read_is_no_empty_one() {
        let mut trial = Trial::new(&["d1"], StandIn::default());
        trial.look(|_| {});
        let list = trial.shelf.open().unwrap().read_bytes(super::super::devices::DEVICES).unwrap().unwrap();
        trial.look(|store| store.write_bytes(super::super::devices::DEVICES, b"[ {").unwrap());
        trial.fails("down");
        assert_eq!((trial.got(0).len(), trial.addresses()), (0, vec!["d1".to_string()]));
        trial.shelf.open().unwrap().write_bytes(super::super::devices::DEVICES, &list).unwrap();
        assert_eq!(trial.got(1).len(), 1, "it is sent once the list reads again");
        // One that is really gone is sent nothing, and its address goes.
        trial.look(|store| store.write_bytes(super::super::devices::DEVICES, b"[]").unwrap());
        trial.fails("down");
        assert_eq!((trial.got(0).len(), trial.addresses()), (1, vec![]));
    }

    #[test]
    fn a_mission_that_asks_is_told_to_a_device() {
        let mut trial = Trial::new(&["d1"], StandIn::default());
        let files = trial.shelf.open().unwrap().agents().unwrap();
        let mission = chat::mission::begin(&files, "A shop", None, Default::default(), Vec::new(), None).unwrap();
        trial.look(|_| {});
        chat::mission::change(&files, &mission.name, |mission| {
            mission.asked.push(chat::mission::Question { what: "Which colour?".into(), ..Default::default() });
            mission.state = chat::mission::State::Waits("a question".into());
            Ok(())
        })
        .unwrap();
        trial.look(|_| {});
        assert_eq!(trial.got(1), [("d1".to_string(), "A shop asks".to_string())]);
    }
}
