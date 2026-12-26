# Design: the server, pairing, and a client that steers (plan Phase 4, tasks 10-13)

The design below is complete enough to build from. I did not edit any file. Facts it depends on:

- **`crates/agent` and `crates/instance` are still placeholders.** There is no in-app host running instances yet (Task 7). So the server is built and tested against a test implementation of the `Instances` trait, and wired to the real one when Task 7 lands. Task 7 should implement this trait rather than invent its own.
- **rustls in this lock has two crypto backends switched on** (`ring` and `aws-lc-rs`, both pulled in by gpui's reqwest). With both on, `ClientConfig::builder()` / `ServerConfig::builder()` find no default and panic. Every config here must say `builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))`.
- **ureq 3.6 cannot take a custom certificate verifier through its normal settings.** Its `unversioned::transport::Connector` trait can, through `Agent::with_parts`. The pinning connector below copies the pattern of ureq's own `RustlsTransport` (src/tls/rustls.rs:242-278). Pin `ureq = "=3.6.0"` in the app, because "unversioned" may change in a minor release.
- **actix-web's `macros` feature needs `actix-macros` and `actix-web-codegen`, which are not in the cargo cache.** With `default-features = false` everything needed is cached. Routes are therefore written as a table (`web::get().to(f)`), which also reads better for a Java reader.
- **The old work's lessons:**
  - Kept from the companion protocol: the code alphabet, "five wrong codes make a new one", the `{error, code}` error shape, 256-bit hex tokens, and refusing by Origin.
  - Kept from learn-arch's server: the SSE body polls a version number with `stream::unfold` + `rt::time::sleep`, so no broadcast channels are needed.
  - Dropped as over-built: the event log with `Last-Event-ID` replay, CORS allowlists, token lifetimes, and MCP.
  - From learn-arch's server.md: macOS's firewall blocked an unsigned binary that bound a LAN address. Expect this here too.

---

## 1. The wire protocol (`protocol: 1`)

### Rules
- Every route is under `/v1/`. HTTP/1.1 over TLS, JSON bodies, request bodies at most 64 KB (`413 too_large`).
- `GET /v1/hello` and `POST /v1/pair` need no token. Everything else needs `Authorization: Bearer <token>`. The token is never accepted in a URL or a cookie.
- **Versioning:** `protocol` appears in hello, in the pair answer, and in the stream's `hello`.
  - Within 1, fields, events and codes may be **added**, never changed. Clients ignore unknown fields (no `deny_unknown_fields`) and unknown events.
  - `Run`'s own shape is part of the protocol. A change to it bumps `PROTOCOL`, and a client says "The Mac runs another version of dry (protocol 2, this one speaks 1): update both."
- **Errors:** status 4xx/5xx with `{"error": "<a sentence>", "code": "<code>"}`.

| status | code | when |
|---|---|---|
| 400 | `bad_request` | a body that does not read, or a bad id |
| 401 | `not_paired` | no token, an unknown one, or a removed device |
| 401 | `wrong_code` | a code that is not the open one (the 5th wrong one makes a new code) |
| 410 | `code_gone` | no code is open, it expired, or it was already used |
| 403 | `origin_refused` | an `Origin` header that is not this server as it was reached |
| 403 | `start_off` | starting an instance while the Mac's switch is off |
| 404 | `not_found` | no instance with that id |
| 409 | `not_now` | `hear` refused it (its own sentence, e.g. "A tool is in the middle…") |
| 409 | `stale` | an answer to a question that is no longer the one waiting |
| 413 | `too_large` | body over 64 KB |
| 500 | `internal` | |

### Routes

| method, path | token | request | 200 answer |
|---|---|---|---|
| `GET /v1/hello` | no | – | `{"protocol":1,"name":"Studio Mac","paired":false,"may_start":false}` (`paired` is true when a valid token was sent) |
| `POST /v1/pair` | no | `{"code":"ABC234","device":"Anna's iPhone"}` | `{"token":"<64 hex>","device":"d3","name":"Studio Mac","protocol":1}` |
| `POST /v1/unpair` | yes | `{}` | `{"done":"This device is forgotten."}` |
| `GET /v1/instances` | yes | – | `{"instances":[Summary…],"may_start":false}` |
| `GET /v1/instances/{id}` | yes | – | `Shown` = `{"instance":Summary,"run":Run}` |
| `GET /v1/instances/{id}/pictures` | yes | – | the pictures its run wrote in its folder: `[{"key","name","at"}…]`, oldest first |
| `GET /v1/instances/{id}/pictures/{key}` | yes | – | one of them, with its `bytes` as base64 |
| `GET /v1/instances/{id}/artifacts` | yes | – | `Seen`: the texts it keeps in front of itself, its plan among them. Not a terminal's screen nor what else runs |
| `GET /v1/events` | yes | – | `text/event-stream` (below) |
| `POST /v1/instances/{id}/say` | yes | `{"words":"also fix the tests"}` | `{"done":"Said."}` |
| `POST /v1/instances/{id}/stop` | yes | `{}` | `{"done":"Stopped."}` |
| `POST /v1/instances/{id}/allow` | yes | `{"call":"call-3","yes":true}` | `{"done":"Allowed."}`. `call` is the `id` in the card's `asks`: it names one question, not only one call (`call-3~41`). If another waits, the answer is `409 stale`. This keeps a phone from approving something else than what it showed. |
| `POST /v1/instances` | yes | `{"engine":"helper","words":"optional first message"}` | `Done`, or `403 start_off`. A client never names a folder: the Mac makes a new one. |

`{id}` must match `[a-z0-9-]{1,40}`, otherwise `400`. POSTs must carry `content-type: application/json`; actix's `web::Json` already returns 400 otherwise.

The missions' routes (`/v1/missions`, one of them, what was said in a chat of it; `say`, `answer`, `stop`, `go-on`), and who may use which: [crates/server/src/missions.rs](../../crates/server/src/missions.rs).

### Event stream (`GET /v1/events`)
```text
retry: 2000

event: hello
data: {"protocol":1,"name":"Studio Mac","may_start":false,"instances":[Shown…]}

event: instance
data: {"instance":Summary,"run":Run}          (whole snapshot, whenever that instance's version grew)

event: gone
data: {"id":"i2"}

event: bye
data: {"error":"This device was removed on the server.","code":"not_paired"}   (then the stream ends)

: ping                                       (every 15 s of quiet)
```
- **Whole `Run` snapshots, no deltas.** A tool result is capped at `MOST_BACK` = 48 KB, so a long run is about 0.1–1 MB. One snapshot per change, coalesced by the 250 ms tick, is under about 1 MB per model step on a LAN.
- **Catch-up after a reconnect:** the new `hello` carries every instance whole. There are no event ids and no log. The client's mirror is replaced, so nothing missed can be missed.
- **The escape hatch, only if it is ever too large:** add a `tail` event (`{id, from, turns, stopped, version}`) inside protocol 1. Not in v1.

### Shared types: `crates/core/src/instances.rs` (the seam) and `crates/core/src/remote/` (the wire)

```rust
// instances.rs
/// What any set of instances offers a window or a server: look at them, and act on one.
/// Every method answers at once; none waits on a model or a network.
pub trait Instances {
    /// Every instance as a card, oldest first.
    fn list(&self) -> Vec<Summary>;
    /// One instance with its run, or None when no instance has that id.
    fn open(&self, id: &str) -> Option<Shown>;
    /// Do one thing. Ok: taken, in a sentence (for a far server: sent; its refusal comes back in `status().notes`).
    fn act(&self, action: Action) -> Result<String, Problem>;
    /// Grows whenever anything here changes. Read it to know whether to read again.
    fn version(&self) -> u64;
    /// How this set is reached, and what went wrong lately.
    fn status(&self) -> Status;
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Summary {
    pub id: String,            // "i3"
    pub name: String,
    pub engine: String,
    pub folder: String,        // the folder's own name only, never its path
    pub doing: Doing,
    pub last: String,          // last words said, at most 200 characters
    pub asks: Option<Call>,    // the call waiting for the person's yes or no
    pub turns: usize,
    pub version: u64,          // this instance's own count of changes
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Doing { Waiting, Thinking, Working { tool: String }, Asking, Stopped, Failed { why: String } }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shown { pub instance: Summary, pub run: Run }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Say { id: String, words: String },
    Stop { id: String },
    Allow { id: String, call: String, yes: bool },
    Start { engine: String, words: Option<String> },
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Status { pub link: Link, pub notes: Vec<String> }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Link { Here, Connecting { to: String }, Live { to: String }, Lost { to: String, why: String }, Removed { to: String } }

pub mod fixture { pub struct Still { /* a fixed list of Shown; records every Action it was given */ } }   // test-only implementation
```
`Doing` comes from `Agent::want(run)` together with the host's last failure: `Nothing`+stopped is Stopped, `Nothing` is Waiting, `Model` is Thinking, `Tool` is Working, `Person` is Asking.

```rust
// remote/mod.rs  (messages and errors; no I/O)
pub const PROTOCOL: u32 = 1;
pub struct Hello { pub protocol: u32, pub name: String, pub paired: bool, pub may_start: bool }
pub struct PairAsk { pub code: String, pub device: String }
pub struct Paired { pub token: String, pub device: String, pub name: String, pub protocol: u32 }
pub struct Words { pub words: String }                 // say
pub struct Answer { pub call: String, pub yes: bool }  // allow
pub struct Start { pub engine: String, #[serde(default)] pub words: Option<String> }
pub struct Done { pub done: String }
pub struct Listed { pub instances: Vec<Summary>, pub may_start: bool }
pub struct Problem { pub error: String, pub code: Code }
#[serde(rename_all = "snake_case")]
pub enum Code { BadRequest, NotPaired, WrongCode, CodeGone, OriginRefused, StartOff, NotFound, NotNow, Stale, TooLarge, Internal, #[serde(other)] Unknown }
impl Code { pub fn status(&self) -> u16 }
pub enum Event { Hello { protocol: u32, name: String, may_start: bool, instances: Vec<Shown> }, Instance(Shown), Gone { id: String }, Bye(Problem) }
impl Event { pub fn name(&self) -> &'static str; pub fn read(name: &str, data: &str) -> Result<Option<Event>, String> /* None: an event this version does not know */ }
```
- All of these derive `Clone, Debug, PartialEq, Serialize, Deserialize`. `Problem` lives here and `instances.rs` uses it.
- `remote/stream.rs`: `pub fn frame(event: &Event) -> String` (the server writes it) and `pub struct Reader` with `feed(&mut self, bytes: &[u8]) -> Vec<(String, String)>`. The reader splits on `\n`, drops `\r`, skips `:` comments and `retry:`, joins several `data:` lines, and decodes only whole lines, so a UTF-8 character split across two chunks is safe. Both clients use it.
- `remote/mirror.rs`: `pub struct Mirror { pub link: Link, pub name: String, pub may_start: bool, pub shown: Vec<Shown>, pub notes: Vec<String>, pub version: u64 }`, with `heard(&mut self, Event)`, `lost(&mut self, why)` and `refused(&mut self, Problem)`. It is plain data the client loops feed, and `Remote` reads it.
- `remote/invite.rs`: `pub struct Pin([u8; 32])` with `from_link`/`to_link` (base64url, no padding, 43 characters) and `to_curl()` (`sha256//` + standard base64), plus `short()` (the first 8 characters as `K7Q2-M9XA`). Also `pub struct Invite { address: String, port: u16, code: String, pin: Pin }` with `link()` and `read(link) -> Result<Invite, String>`.

## 2. Pairing and trust

**The pairing code:**
- 6 characters from `ABCDEFGHJKLMNPQRSTUVWXYZ23456789` (32 symbols, about 1.07e9 codes). Shown as `ABC-234`, matched ignoring case, dashes and spaces.
- A code exists **only while the Mac's "Pair a device" sheet is open**. It lasts 5 minutes and works once; it is used up before the token is sent.
- 5 wrong tries in a row make a new code, and the sheet redraws; the new code keeps the sheet's first deadline, and 20 wrong tries in all close the sheet's door.
- The code lives in memory only, as `Door { open: Option<OpenCode { code, opened_at, wrong: u8 }> }`, and is checked by pure functions that are given `now`.

**Token:**
- 32 random bytes from `ring::rand::SystemRandom`, written as 64 lowercase hex characters.
- The server keeps only `hex(SHA-256(token))` in the device list: `Device { id: "d3", name, hash, paired: u64, seen: u64 }`. `seen` is written when a stream starts, not on every request.
- A lookup compares hashes, so timing tells an attacker nothing.
- No expiry in v1. Removing a device on the Mac is the way to cut one off.

**Client storage:**
- Native: the document `remote` in its own store, `{ address, port, pin, token, name }`.
- Browser: `localStorage["dry.remote"]` **on the server's own origin**. That origin serves only our page, and a session-only token would mean pairing again whenever the tab closes.

**The Mac's identity:**
- Made once by `rcgen` 0.14 with ECDSA P-256 (`KeyPair::generate()`, ring).
- The certificate's names are `localhost`, `127.0.0.1` and the LAN addresses at the time it is made. Names only matter to browsers; native clients pin the key.
- Kept as bytes in the app's store: `server/certificate.der` and `server/key.der` (PKCS#8), under the git-ignored `state/`.
- **The pin is the public key, not the certificate:** `base64(SHA-256(SubjectPublicKeyInfo DER))`. That is exactly curl's `--pinnedpubkey sha256//…` form, and a certificate remade with new addresses keeps the same pin, so nobody has to pair again.

**The QR picture** is a link, so the iPhone's Camera app can open it:
```text
https://192.168.1.20:8443/#pair=ABC234&pin=<43 base64url chars>
```
- The part after `#` never reaches a server or its logs.
- The address is the LAN IPv4 found with `UdpSocket::bind("0.0.0.0:0")` then `.connect("192.0.2.1:9")` then `local_addr()`. This sends no packet and needs no extra crate.
- Under the picture, the Mac shows the address, the code, and "Check: K7Q2-M9XA" (`Pin::short`).
- QR squares come from `qrcode` 0.15 (`default-features = false`): `QrCode::new(link)?.to_colors()` with `width()` gives a grid of booleans the app draws. No image is needed.

**Steps, native client (a second Mac copy, or the iPhone build):**
1. The person pastes the link (on the iPhone, Universal Clipboard from the Mac's "Copy link"), or types the address and code.
2. **With a link:** the client connects with the `Pinned` verifier and `POST /v1/pair`s the code.
3. **Typed:** the client connects once with a `Learn` verifier that records the key's hash. It shows "Check: K7Q2-M9XA — does the Mac show the same?" and sends the code only after "yes". That is trust on first use, confirmed by eye.
4. It saves `{address, port, pin, token}` and opens `GET /v1/events`.

**Native pinning (`crates/app/src/remote/pinned.rs`):**
```rust
#[derive(Debug)]
struct Pinned { pin: [u8; 32], provider: Arc<CryptoProvider> }
impl ServerCertVerifier for Pinned {
    fn verify_server_cert(&self, end_entity, _intermediates, _name, _ocsp, _now) -> Result<ServerCertVerified, rustls::Error> {
        // The address may change; the key is the Mac's identity, so only the key is checked, not the name.
        let cert = webpki::EndEntityCert::try_from(end_entity).map_err(|_| Error::InvalidCertificate(CertificateError::BadEncoding))?;
        let seen = ring::digest::digest(&ring::digest::SHA256, cert.subject_public_key_info().as_ref());
        if seen.as_ref() == self.pin { Ok(ServerCertVerified::assertion()) }
        else { Err(Error::InvalidCertificate(CertificateError::ApplicationVerificationFailure)) }
    }
    // These two MUST really check: they prove the server holds the private half of the pinned key.
    fn verify_tls12_signature(&self, m, c, d) { rustls::crypto::verify_tls12_signature(m, c, d, &self.provider.signature_verification_algorithms) }
    fn verify_tls13_signature(&self, m, c, d) { rustls::crypto::verify_tls13_signature(m, c, d, &self.provider.signature_verification_algorithms) }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> { self.provider.signature_verification_algorithms.supported_schemes() }
}
```
- It is plugged into ureq as `PinnedTls`, a `Connector<In>` that wraps the TCP transport in `rustls::StreamOwned<ClientConnection, TransportAdapter>`. Built as `Agent::with_parts(config, ().chain(TcpConnector::default()).chain(PinnedTls{..}), DefaultResolver::default())`.
- The `ServerName` is `ServerName::IpAddress` (or the DNS name typed).
- A wrong key reads: "This is not the server you paired with: its key differs. If that server was made new, pair again."
- Stream settings: `timeout_per_read(Some(45 s))`, three missed pings. This is how a dead Wi-Fi link is noticed. It is not a model call, so the "no timeouts on a model call" rule is kept.

**Browser clients: what is possible, honestly:**
- **A page cannot check a fingerprint.** JS never sees the certificate. A cross-origin `fetch` to a self-signed host fails with a bare network error; there is no warning page for subresources.
- **What works: the server serves the web app itself** (`dist/` from `trunk build`) at `https://<mac>:8443/`.
  - The person opens the link from the QR, the browser shows its "not private" warning once, and the person proceeds (Chrome: Advanced, then Proceed; iOS Safari: "visit this website").
  - From then on the page and API are **same-origin**: no CORS at all. The page reads `#pair=&pin=` and pairs.
  - Trust here is the click-through plus the one-time code. That is weaker than native: someone in the middle at the moment of the click could relay the code. The Mac's device list, with a name and time for every pairing, is the check.
  - **Test on devices:** whether a clicked-through https page is a secure context with WebGPU/WebGL and OPFS in iOS Safari and Chrome, and how long the exception lasts.
- **Plain http on loopback** (a second listener on `127.0.0.1` only) makes the Mac's own browser a secure context without a warning. That listener would need a Host check (`127.0.0.1:<port>` / `localhost:<port>`, otherwise `403 host_refused`). Cut from v1.
- **A user-trusted certificate:** iOS's "Certificate Trust Settings" lists only installed *root* certificates, so it would need a small CA plus a leaf certificate. Later.
- **EventSource cannot send `Authorization`**, so the browser does not use it. It reads the stream with `fetch` and `response.body.getReader()`, feeding the same core `Reader`. One auth method, no cookies.

**iOS:**
- `Info.plist` needs `NSLocalNetworkUsageDescription` ("dry connects to the Mac you paired with on your home network.").
  - iOS 14+ asks the person on the first LAN connection; until they agree, connects fail.
  - No `NSBonjourServices`, because there is no Bonjour.
- **ATS** covers URLSession/CFNetwork. ureq over `std::net` sockets is not covered, so **no ATS exception** is needed. If URLSession is ever used: `NSAllowsLocalNetworking`.
- **Must be tested on a real phone:** the local-network prompt (the simulator uses the Mac's network and, I believe, never asks), what the connect error looks like before permission, and reconnecting after the app is suspended and resumed.
- **No iOS app bundle exists in the repo.** Task 13 must also make a `.app` with an `Info.plist` for `xcrun simctl install`.
- **macOS:** the firewall may ask "accept incoming connections?" when the app binds `0.0.0.0`, possibly after every rebuild of an unsigned binary (seen in learn-arch's test run).

## 3. Threat model

| who / what | could try | the rule that removes it |
|---|---|---|
| anyone on the same Wi-Fi, no token | read or steer instances | every route but hello and pair is `401 not_paired`; nothing is sent in plain text (TLS) |
| the same, guessing codes | pair | a code exists only while the sheet is open, lasts 5 min from when the sheet opened, works once; 5 wrong tries make a new one and 20 in all close the door (each guess is right once in 32^6, so at most about 20 in 1.07e9, 1 in 50 million, per sheet) |
| a man in the middle on the Wi-Fi (ARP spoof, rogue access point) | pretend to be the Mac | native: the key pin plus the real handshake-signature check refuse it. Browser: a new warning appears, a remaining risk; every new device is listed on the Mac |
| a replayed code or pair request | get a second token | single use, used up before the answer; sent inside TLS; 5 min life |
| a leaked token | steer | never in URLs, logs or cookies (header only); 256 bits; the server keeps only its hash |
| a lost phone | steer and approve commands | remove the device on the Mac: its hash is deleted, the next request gets 401, and its open stream gets `bye` on the next tick (≤250 ms), because every stream checks its device each tick |
| a malicious page in the Mac's browser (CSRF) | POST an action | no cookies, so it holds no credentials; the server never sends CORS headers, so the JSON-POST preflight fails; an `Origin` header that is not `https://<the Host the request reached>` gets `403 origin_refused` |
| DNS rebinding | call the server under the attacker's name | the `Origin` rule does not catch it (`Host` and `Origin` carry the same attacker name); the certificate is not valid for that name, so the browser refuses subresources, and there is still no token, since no credential rides along by itself. (A loopback http listener would add the Host check.) |
| a stolen `state/` folder | impersonate the Mac or devices | devices are only hashes; `key.der` would let someone impersonate the Mac. It is git-ignored; Keychain later |
| a paired client wanting more | key, endpoints, files, starting things | no route exists. `Shown` never carries `Agent` or `Endpoint` or a path; the folder is only its last name. Start is `403 start_off` unless the switch is on. A client never names a folder. `allow` needs the matching call id |

**A remote may never:**
- read the model key, the endpoint files or the environment;
- change endpoints or engines;
- pick a folder, or read or write any file except through what the run itself shows;
- start an instance unless the Mac's switch allows it;
- see, list or remove other devices;
- flip any server switch.

## 4. Code structure

- **`Instances`** (core): the one seam the window and the server both use.
  - `Local` is Task 7's in-process host: `Mutex<Book>` of entries `{summary, agent, run, problem}`, one worker thread per busy instance, an `AtomicU64` version.
  - `Remote` (app): `Arc<Mutex<Mirror>>` plus an outbox.
  - `fixture::Still` (core): for tests and the example server.
  - Local's `act` runs `agent.hear` under the lock (and checks `Allow.call` against `run.waiting()`, otherwise `stale`), then wakes the worker.
  - Remote's `act` queues the action. A refusal from the server goes into `Mirror.notes`.
- **`Devices`** (server crate): "the devices allowed in". `MemoryDevices` is for tests and the example; the app's `KeptDevices` writes the document `server/devices` through its `Store`.
  ```rust
  pub trait Devices: Send + Sync { fn list(&self) -> Vec<Device>; fn find(&self, hash: &str) -> Option<Device>;
      fn add(&self, device: Device) -> Result<(), String>; fn forget(&self, id: &str) -> Result<(), String>; fn seen(&self, id: &str, now: u64); }
  ```
- **The server is a library crate, `crates/server` (dry-server), started from the app on its own thread.** A separate binary would need a second protocol to share the live instances with the window. A library shares one `Arc<dyn Instances + Send + Sync>`.
  - GPUI's executor is not tokio, so actix runs in its own `actix_web::rt::System` on a std thread with `.workers(1)`.
  - Set `.disable_signals()` so actix does not take over the app's Ctrl-C, and `.shutdown_timeout(1)` because streams never end.
  - `start` sends the bind result back over a std `mpsc` channel, so a busy port becomes a sentence.
  - `Running::stop` calls `handle.stop(false)` (the command is sent at once; the returned future is dropped) and joins the thread.
- **Broadcasting changes without async machinery:**
  - Each SSE response is one `futures_util::stream::unfold` loop that sleeps 250 ms and then calls a **pure** `events::next(watch, &devices_ok, instances) -> (Vec<Event>, Watch)`.
  - `Watch { device: String, sent: BTreeMap<String, u64>, seen_version: u64, quiet: u32 }` is plain data.
  - There are no channels, no broadcast and no log. Async appears only in `events.rs` and the handler signatures (`// (async: actix calls handlers this way; nothing in here waits)`).
- **The window** polls `instances.version()` every 250 ms with a GPUI timer and redraws when it grows. That is the same pattern, and the snapshot stays visible.
- **The client loops do the I/O:** native in `remote/native.rs` (two threads: stream reader and outbox sender; reconnect after 1, 2, 4… up to 15 s; `bye` with `not_paired` sets `Link::Removed` and stops), browser in `web/remote.rs` (`spawn_local`). Both only feed `Mirror`, which decides.

## 5. Files and dependencies

### Files

| file | purpose / main signatures |
|---|---|
| `crates/core/src/instances.rs` | the trait and data above, plus `fixture::Still`; `pub fn doing(want: &Want, run: &Run, problem: Option<&str>) -> Doing`; `pub fn summary(...)` |
| `crates/core/src/remote/mod.rs` | messages, `Problem`, `Code::status`, `Event::read/name`, `PROTOCOL` |
| `crates/core/src/remote/invite.rs` | `Pin`, `Invite::link/read` |
| `crates/core/src/remote/stream.rs` | `frame(&Event) -> String`, `Reader::feed` |
| `crates/core/src/remote/mirror.rs` | `Mirror::heard/lost/refused` |
| `crates/core/src/lib.rs` | +2 lines (`pub mod instances; pub mod remote;`) |
| `crates/server/Cargo.toml`, `src/lib.rs` | `Setup { port, name, identity: Identity, may_start: bool }`; `pub fn start(setup, instances: Arc<dyn Instances + Send + Sync>, devices: Arc<dyn Devices>) -> Result<Running, String>`; `Running { address, pin }` with `open_code(&self, now) -> Invite`, `close_code()`, `allow_start(bool)`, `stop(self)` |
| `crates/server/src/routes.rs` | one short handler per route; `fn problem(Problem) -> HttpResponse` |
| `crates/server/src/guard.rs` | `fn device(request, devices) -> Result<Device, Problem>` (bearer then hash then find); `fn same_origin(origin: Option<&str>, host: Option<&str>) -> Result<(), Problem>` (pure) |
| `crates/server/src/pairing.rs` | pure `Door` (`open(now, letters: [u8; 6]) -> String`, `try_code(given, now) -> Result<(), Problem>`); `token(bytes: [u8; 32]) -> (String, String)` giving the token and its hash; `hash(token)` |
| `crates/server/src/devices.rs` | `Device`, `Devices`, `MemoryDevices` |
| `crates/server/src/events.rs` | `Watch`, pure `next`, `stream(...)` |
| `crates/server/src/identity.rs` | `Identity { certificate: Vec<u8>, key: Vec<u8> }`, `make(addresses) -> Result`, `pin()`, `tls() -> Result<rustls::ServerConfig, String>`; `pub fn lan_address() -> Option<Ipv4Addr>` |
| `crates/server/src/qr.rs` | `squares(link) -> Result<(usize, Vec<bool>), String>` |
| `crates/server/examples/serve.rs` | `cargo run -p dry-server --example serve -- 8443`: fixture instance `i1` (asking `shell ls`, call `call-1`); prints `listening`, `pin sha256//…`, `code ABC234`; stdin `pair`, `forget d1` |
| `crates/app/src/serve/mod.rs` (native, not iOS) | the server switch: load or make the identity in the Store, build `Setup`, keep `Running` in a GPUI Global; tools `serve`, `pair_device`, `forget_device`, `allow_starting` |
| `crates/app/src/serve/devices.rs` | `KeptDevices` (document `server/devices`) |
| `crates/app/src/remote/mod.rs` | `Remote` implementing `Instances` over the `Mirror`; tools `connect {link \| address, code}`, `disconnect` |
| `crates/app/src/remote/native.rs` | ureq loops (native and iOS) |
| `crates/app/src/remote/pinned.rs` | `Pinned`, `Learn`, `PinnedTls` connector |
| `crates/app/src/web/remote.rs` | fetch and `getReader` loop, `localStorage` |
| `ui/objects/server.md`, `ui/objects/devices.md`, page Markdown | what the server page shows; a `qr` element drawing the squares (the one Rust UI addition, in `elements.rs`) |

### Dependencies (all in `~/.cargo/registry`; add to root `[workspace.dependencies]` in one edit)

| crate | version and features | already in Cargo.lock? |
|---|---|---|
| `actix-web` | `4.20.0`, `default-features = false, features = ["rustls-0_23"]` | no, but every dependency it needs is cached (actix-http 3.22.1, actix-server 2.10.1, actix-rt 2.16.0, actix-tls 3.6.1, actix-router 0.5.8, tokio-rustls 0.26.6, …) |
| `futures-util` | `0.3.34`, `default-features = false` | yes |
| `rustls` | `0.23.48`, `default-features = false, features = ["ring", "std", "tls12"]` | yes |
| `rustls-webpki` | `0.103.17` (client, for `EndEntityCert::subject_public_key_info`) | yes |
| `ring` | `0.17.14` (SHA-256 and random bytes for both sides; this replaces sha2 and getrandom) | yes |
| `rcgen` | `0.14.10`, `default-features = false, features = ["ring"]` (needs yasna 0.6.0, cached) | no |
| `qrcode` | `0.15.0`, `default-features = false` | no |
| `ureq` | `=3.6.0` (client) | yes |
| `base64` | `0.22.1` | yes |

- **Not cached:** `actix-macros`, `actix-web-codegen`, `local-channel` (ws), `cookie`, `brotli`, `zstd`, `sha1`, `eventsource`, `if-addrs`. All of them are avoided by the feature choices above.
- There is no ready SSE client crate. The native client reads the stream with ureq's `into_body().into_reader()` and the core `Reader`. gpui's reqwest fork is async/tokio, so it does not fit.
- **Check the offline build first:** `cargo build -p dry-server --offline`.
- **The app's Cargo.toml:**
  - `dry-server` only under `cfg(not(any(target_family = "wasm", target_os = "ios")))`.
  - `ureq`, `rustls`, `rustls-webpki` and `ring` under `cfg(not(target_family = "wasm"))`.
  - web-sys gains `Request`, `RequestInit`, `Headers`, `Response`, `ReadableStream`, `ReadableStreamDefaultReader`, `Storage`, `Location`.

## 6. Order of work

1. **T1, core types** (`instances.rs`, `remote/*`, `lib.rs` +2 lines). No dependencies.
   - Tests: an Event's frame read back by `Reader` is the same, including split chunks and CRLF; an unknown event is skipped; an invite link reads back; a bad pin is refused; `Mirror.heard(Hello)` replaces everything; `Gone` removes; `Bye` sets `Removed`; `Code::status`; `doing` for each `Want`.
   - Check: `cargo test -p dry-core` and `cargo check -p dry-core --target wasm32-unknown-unknown`.
2. **T2, server crate**: depends on T1. Owns root `Cargo.toml`/`Cargo.lock`, adding every workspace dependency in the table at once, including the ones T3 uses.
   - Tests (in-process, `rt::System::new().block_on` + `actix_web::test`): a used code, an old code, the 5th wrong code makes a new one, a removed device gets 401 and the stream gets `bye`, `stale` allow, `start_off`, `origin_refused`, an oversized body, a pin that matches the key.
   - With `cargo run -p dry-server --example serve -- 8443` running, `S=https://127.0.0.1:8443`, `CODE` and `PIN` from its output:
   ```sh
   curl -sk $S/v1/hello                                                         # 200 paired:false
   curl -sk -o /dev/null -w '%{http_code}\n' $S/v1/instances                     # 401
   curl -sk -H 'content-type: application/json' -d '{"code":"ZZZZZZ","device":"curl"}' $S/v1/pair   # 401 wrong_code
   TOKEN=$(curl -sk -H 'content-type: application/json' -d "{\"code\":\"$CODE\",\"device\":\"curl\"}" $S/v1/pair | jq -r .token)
   curl -sk -H 'content-type: application/json' -d "{\"code\":\"$CODE\",\"device\":\"x\"}" $S/v1/pair   # 410 code_gone
   A="authorization: Bearer $TOKEN"; J='content-type: application/json'
   curl -sk -H "$A" $S/v1/instances                                             # 200 listed
   curl -sk -H "$A" $S/v1/instances/i1                                          # 200 {instance, run}
   curl -sk -H "$A" -o /dev/null -w '%{http_code}\n' $S/v1/instances/nope       # 404
   curl -skN -H "$A" $S/v1/events                                               # hello, then instance events (leave open in a 2nd terminal)
   curl -sk -H "$A" -H "$J" -d '{"call":"wrong","yes":true}' $S/v1/instances/i1/allow   # 409 stale
   curl -sk -H "$A" -H "$J" -d '{"call":"call-1","yes":true}' $S/v1/instances/i1/allow  # 200; the stream shows the new version
   curl -sk -H "$A" -H "$J" -d '{"words":"hi"}' $S/v1/instances/i1/say          # 200 or 409 not_now
   curl -sk -H "$A" -H "$J" -d '{}' $S/v1/instances/i1/stop                     # 200
   curl -sk -H "$A" -H "$J" -d '{"engine":"helper"}' $S/v1/instances             # 403 start_off
   curl -sk -H "$A" -H 'origin: https://evil.example' $S/v1/instances           # 403 origin_refused
   curl -s -k --pinnedpubkey "sha256//$PIN" $S/v1/hello                          # 200 (curl checks the pin even with -k)
   curl -s -k --pinnedpubkey "sha256//AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=" $S/v1/hello; echo $?   # 90
   # type `forget d1` in the example's terminal: the open stream prints `bye` and ends; then
   curl -sk -o /dev/null -w '%{http_code}\n' -H "$A" $S/v1/instances            # 401
   ```
3. **T3, native client** (`crates/app/src/remote/{mod,native,pinned}.rs`, `crates/app/Cargo.toml` with both T3 and T4 lines). Runs in parallel with T2 once T1 is in.
   - Tests: `Pinned` accepts the right key and refuses another, against a rustls server in the test with an rcgen certificate; the signature check fails for a certificate whose key the server does not hold.
   - Live check: against the T2 example, a test binary or the app connects, mirrors `i1`, and sends allow.
   - Check: `cargo check -p dry --target aarch64-apple-ios-sim` still passes.
4. **T4, the server inside the app** (`serve/`, `ui/objects/server.md`, `devices.md`, the `qr` element, tools). Needs T2 and Task 7's `Local`.
   - Checks: the switch shows the address; Pair shows the QR, code and check; a device appears in the list; removing it cuts the curl stream.
   - `main.rs` is touched only to hold the Global; coordinate with its owner.
5. **T5, connecting** (the connect tools and screen; two copies of the app on the Mac, one serving and one connected; a message both ways; kill the server's Wi-Fi or restart it and watch Lost, then Live again). The browser path (`web/remote.rs` + serving `dist/`) is a separate file set and can run in parallel with T4.
6. **T6, the phone:** app bundle and `Info.plist`, then the simulator (pair by pasted link, open, say, allow, stop).

**What can run at once:**
- After T1: T2 ∥ T3.
- After T2: T4 ∥ T5-browser.
- Only T2 edits the root `Cargo.toml`/`Cargo.lock`; only T3 edits `crates/app/Cargo.toml`.

**What only a real phone can prove:** the local-network permission prompt and the error before it, reaching the Mac over real Wi-Fi through macOS's firewall, reconnecting after iOS suspends the app, Universal Clipboard paste in a GPUI app on iOS, and the browser path (Safari click-through plus WebGPU in that page).

## 7. Cut from v1 (the goal still holds)

- Starting instances from a client: the route can always answer `403 start_off` until later.
- The loopback plain-http listener and its Host check.
- The browser client and serving `dist/`. These are needed for "the browser page connected" in Task 12, not for Checkpoint D.
- An in-app QR scanner (paste or type instead), Keychain storage, token expiry, renaming devices, Bonjour/mDNS discovery.
- Deltas, an event log and `Last-Event-ID`, CORS, compression, per-device rights, push notifications, tunnel host names.
- If time is short, the typed path with its "Check: K7Q2-M9XA" step can wait: on the phone it then needs the pasted link.

**What Checkpoint D needs:** T1, T2, T3, T4, the native part of T5, and T6.

### Critical files for implementation
- crates/core/src/engine/mod.rs (`Agent::want`/`hear`: what `act` and `doing` sit on; note `waiting()` uses `expect`)
- crates/core/src/engine/run.rs (`Run`, `Call`, `Want`, `Heard`: what travels whole on the wire)
- crates/app/src/main.rs (where the `Instances` and server Globals and the 250 ms version poll attach)
- crates/app/src/web/mod.rs (the browser start, where a remote mode would branch)
- Cargo.toml (workspace members and the dependency pins above)
- dry-archive/dry-learn-arch/crates/server/src/live.rs (the polling `stream::unfold` SSE pattern to copy, lines 291-325)
- ~/.cargo/registry/src/index.crates.io-*/ureq-3.6.0/src/tls/rustls.rs (lines 40-90 and 242-278: the connector and transport to copy for `PinnedTls`)
