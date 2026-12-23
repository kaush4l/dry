//! Calls: what only a program on the server's own machine may ask, beside
//! `quit`. The command line is such a program: it holds the token of the
//! host's own file (`local.rs`), and through these two routes it does
//! everything the person's own window does.
//!
//! | method, path    | sends     | 200 answer |
//! |-----------------|-----------|------------|
//! | `POST /v1/call` | `CallAsk` | `Done`: the tool's own words. The host has looked by then, so what the tool asked for runs. `409 refused` with the tool's own sentence when it refuses |
//! | `POST /v1/wait` | `WaitAsk` | `Waited`: how the wait ended, `timed_out` too |
//! | `GET /v1/pairing` | –       | `OpenPairing`: the pairing code open now, as the server's own page shows it. `410 code_gone` when none is |
//! | `GET /v1/devices` | –       | `ListedDevices`: every paired device, without the hash of its token; the remote control is marked, with its grant |
//!
//! ```text
//!   dry new shell ── POST /v1/call {"tool":"start_session",…} ──► the app's tool writes the session's document
//!                                                              ──► the host looks: the shell runs
//!                                                              ◄── {"done":"shell-4: …"}
//!   dry wait shell-4 --text ok ── POST /v1/wait ──► asked each time a program wrote, and ten times a second
//!                                               ◄── {"waited":"matched","text":"…"}
//! ```
//!
//! All four are refused to everybody else, as `quit` is (`guard::local`): a
//! paired device with `401 not_paired`, a page in a browser with `403
//! origin_refused`. A tool can do whatever the app can (start a program in
//! any folder, switch the server on), so no device and no page ever calls
//! one; they are refused before the body is read. A pairing code lets a
//! new device in, so no device reads one either: it is shown at the
//! server's own machine, on its page or in its terminal (`dry pair`).
//! The code is opened as the page's button opens it, by the tool
//! `pair_device`; `pairing` only reads what the door holds.
//!
//! A tool that moves the server to another address (`serve`, switching it
//! on or off) loses its own answer: the look it causes stops this server,
//! and the connection with it. The tool has run; whoever called reads the
//! host's file again.
//!
//! A wait holds no thread: it is asked again when a program wrote
//! (`Shared::fed`) and ten times a second besides, until it is over or its
//! time is up. A wait that is let go of (the program that asked went away)
//! simply stops being asked.

use crate::guard;
use crate::routes::{answer, problem_response, read_json};
use crate::sessions::host_looked;
use crate::shared::Shared;
use actix_web::rt::time::{Instant, sleep};
use actix_web::web::{self, Data, Payload};
use actix_web::{HttpRequest, HttpResponse};
use crate::shared::now;
use dry_core::remote::{CallAsk, Code, Done, ListedDevices, MOST_WAIT_SECONDS, OpenPairing, PairedDevice, Problem, WaitAsk, Waited};
use futures_util::future::select;
use std::pin::pin;
use std::time::Duration;

/// How often a wait is asked again when nothing was told: for what changes
/// with no word (a screen that went quiet).
const ASKED_EVERY: Duration = Duration::from_millis(100);

/// The four routes. Given to actix's `App` by `routes::table`.
pub fn table(config: &mut web::ServiceConfig) {
    config
        .route("/v1/call", web::post().to(post_call))
        .route("/v1/wait", web::post().to(post_wait))
        .route("/v1/pairing", web::get().to(get_pairing))
        .route("/v1/devices", web::get().to(get_devices));
}

async fn get_pairing(request: HttpRequest, shared: Data<Shared>) -> HttpResponse {
    answer(pairing(&request, &shared))
}

async fn get_devices(request: HttpRequest, shared: Data<Shared>) -> HttpResponse {
    answer(devices(&request, &shared))
}

/// The pairing code open now, as a person reads it.
fn pairing(request: &HttpRequest, shared: &Shared) -> Result<OpenPairing, Problem> {
    guard::local(request, shared)?;
    let now = now();
    let gone = || Problem::new(Code::CodeGone, "No pairing code is open: none was asked for, it was used, or it ran out.");
    let invite = shared.invite(now).ok_or_else(gone)?;
    // What the code gives whoever trades it, and when it runs out: so the
    // person's terminal can say both (`dry pair --qr`).
    let (grant, until) = shared.carried(now).ok_or_else(gone)?;
    Ok(OpenPairing::of(&invite).carrying(grant, until))
}

/// Every paired device, as the server's page lists it: never the hash of
/// its token.
fn devices(request: &HttpRequest, shared: &Shared) -> Result<ListedDevices, Problem> {
    guard::local(request, shared)?;
    let listed = shared.devices.list().into_iter().map(|device| PairedDevice { id: device.id, name: device.name, paired: device.paired, seen: device.seen, remote: device.remote, grant: device.grant });
    Ok(ListedDevices { devices: listed.collect() })
}

async fn post_call(request: HttpRequest, shared: Data<Shared>, body: Payload) -> HttpResponse {
    if let Err(refused) = guard::local(&request, &shared) {
        return problem_response(refused);
    }
    let asked = match read_json::<CallAsk>(&request, body).await {
        Ok(asked) => asked,
        Err(problem) => return problem_response(problem),
    };
    let called = shared.sessions.call(&asked.tool, asked.arguments);
    // Refused or not, the tool may have written something: the host looks.
    host_looked(&shared).await;
    answer(called.map(|done| Done { done }).map_err(|why| Problem::new(Code::Refused, why)))
}

async fn post_wait(request: HttpRequest, shared: Data<Shared>, body: Payload) -> HttpResponse {
    if let Err(refused) = guard::local(&request, &shared) {
        return problem_response(refused);
    }
    match read_json::<WaitAsk>(&request, body).await {
        Ok(asked) => answer(wait(&shared, asked).await),
        Err(problem) => problem_response(problem),
    }
}

/// How long a wait may last: what was asked, within what a wait may be.
pub fn at_most(seconds: f64) -> Result<Duration, Problem> {
    if seconds.is_nan() || seconds < 0.0 {
        return Err(Problem::new(Code::BadRequest, format!("{seconds}: not a number of seconds to wait.")));
    }
    Ok(Duration::from_secs_f64(seconds.min(MOST_WAIT_SECONDS)))
}

/// Ask the app again and again whether what is waited for is so, until it
/// is, it never can be, or the time is up.
async fn wait(shared: &Shared, asked: WaitAsk) -> Result<Waited, Problem> {
    let until = Instant::now() + at_most(asked.seconds)?;
    let mut waiting = shared.sessions.wait(&asked.id, asked.until)?;
    loop {
        // Read before asking, so what is told between the asking and the
        // wait ends the wait at once.
        let told = shared.fed.count();
        if let Some(over) = waiting.look() {
            return over;
        }
        // (`saturating_duration_since`: the time left, or none when it is up.)
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Ok(Waited::TimedOut);
        }
        select(pin!(shared.fed.told_since(told)), pin!(sleep(left.min(ASKED_EVERY)))).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::{Device, MemoryDevices};
    use crate::pairing::hash;
    use crate::routes::table as routes;
    use crate::sessions::fixture::Scripted;
    use actix_web::test::{TestRequest, call_service, init_service, read_body_json};
    use actix_web::{App, rt};
    use dry_core::instances::fixture::Still;
    use dry_core::remote::May;
    use serde_json::json;
    use std::sync::Arc;

    const TOKEN: &str = "token-of-d1";
    const LOCAL: &str = "the-hosts-own-token";

    /// A server on port 8443 with the device `d1` paired, a local token,
    /// and the scripted app with every switch on: no switch lets a device
    /// reach these routes.
    fn shared() -> (Data<Shared>, Arc<Scripted>) {
        let devices = Arc::new(MemoryDevices::new());
        crate::Devices::add(devices.as_ref(), Device { id: "d1".into(), name: "phone".into(), hash: hash(TOKEN), paired: 1, seen: 1, remote: false, grant: None }).unwrap();
        let scripted = Arc::new(Scripted::allowing(May { see_sessions: true, type_into_sessions: true, open_sessions: true }));
        let shared = Shared::new("Studio Mac", Arc::new(Still::new(vec![])), devices, Arc::new(crate::Fixed { may_start: true }))
            .reached_locally(Some(crate::Local::of(LOCAL)))
            .with_sessions(Arc::new(Arc::clone(&scripted)))
            .shown_at("192.168.1.20", dry_core::remote::Pin([7; 32]));
        shared.listens_on(8443);
        (Data::new(shared), scripted)
    }

    fn from_here(request: TestRequest) -> TestRequest {
        request.peer_addr("127.0.0.1:50000".parse().unwrap()).insert_header(("host", "127.0.0.1:8443"))
    }

    fn local(request: TestRequest) -> TestRequest {
        from_here(request).insert_header(("authorization", format!("Bearer {LOCAL}")))
    }

    fn call() -> TestRequest {
        TestRequest::post().uri("/v1/call").set_json(json!({ "tool": "start_session", "arguments": { "kind": "shell", "folder": "/tmp" } }))
    }

    fn wait_for(text: &str, seconds: f64) -> TestRequest {
        TestRequest::post().uri("/v1/wait").set_json(json!({ "id": "shell-3", "until": { "text": text }, "seconds": seconds }))
    }

    #[test]
    fn call_and_wait_are_refused_to_a_paired_device_to_a_page_and_to_anything_not_local() {
        let (shared, scripted) = shared();
        rt::System::new().block_on(async {
            let app = init_service(App::new().app_data(shared).configure(routes)).await;
            let device = ("authorization", format!("Bearer {TOKEN}"));
            let host_token = ("authorization", format!("Bearer {LOCAL}"));
            let all: [fn() -> TestRequest; 4] = [call, || wait_for("x", 0.0), || TestRequest::get().uri("/v1/pairing"), || TestRequest::get().uri("/v1/devices")];
            for make in all {
                // A paired device, from the home network and from this machine itself.
                let far = make().peer_addr("192.168.1.30:50000".parse().unwrap()).insert_header(("host", "192.168.1.20:8443")).insert_header(device.clone());
                let refused = call_service(&app, far.to_request()).await;
                assert_eq!(refused.status(), 401);
                let problem: Problem = read_body_json(refused).await;
                assert_eq!(problem.code, Code::NotPaired);
                assert!(problem.error.starts_with("Only a program on the server's own machine"), "{}", problem.error);
                assert_eq!(call_service(&app, from_here(make()).insert_header(device.clone()).to_request()).await.status(), 401);
                // Nobody at all; and the host's token from another machine, or to another name.
                assert_eq!(call_service(&app, from_here(make()).to_request()).await.status(), 401);
                let elsewhere = make().peer_addr("192.168.1.30:50000".parse().unwrap()).insert_header(("host", "127.0.0.1:8443")).insert_header(host_token.clone());
                assert_eq!(call_service(&app, elsewhere.to_request()).await.status(), 401);
                let renamed = make().peer_addr("127.0.0.1:50000".parse().unwrap()).insert_header(("host", "evil.example:8443")).insert_header(host_token.clone());
                assert_eq!(call_service(&app, renamed.to_request()).await.status(), 401);
                // A page, even this server's own, even with the token.
                let page = local(make()).insert_header(("origin", "https://127.0.0.1:8443"));
                let refused = call_service(&app, page.to_request()).await;
                assert_eq!(refused.status(), 403);
                assert_eq!(read_body_json::<Problem, _>(refused).await.code, Code::OriginRefused);
            }
        });
        assert_eq!(scripted.asked(), Vec::<String>::new(), "no tool was called");
        assert_eq!(scripted.state.lock().unwrap().looks, 0);
    }

    #[test]
    fn a_local_program_reads_the_open_pairing_code_and_the_devices_without_their_hashes() {
        let (shared, _scripted) = shared();
        rt::System::new().block_on(async {
            let app = init_service(App::new().app_data(shared.clone()).configure(routes)).await;
            // No code is open until one is asked for.
            let none = call_service(&app, local(TestRequest::get().uri("/v1/pairing")).to_request()).await;
            assert_eq!(none.status(), 410);
            let problem: Problem = read_body_json(none).await;
            assert_eq!((problem.code, problem.error.as_str()), (Code::CodeGone, "No pairing code is open: none was asked for, it was used, or it ran out."));

            // Opened, as the app opens it: read out as its page shows it.
            let code = shared.door().open(now(), [0, 1, 2, 3, 4, 5]);
            assert_eq!(code, "ABCDEF");
            let open: OpenPairing = read_body_json(call_service(&app, local(TestRequest::get().uri("/v1/pairing")).to_request()).await).await;
            assert_eq!((open.code.as_str(), open.address.as_str()), ("ABC-DEF", "192.168.1.20:8443"));
            assert_eq!(open.check, dry_core::remote::Pin([7; 32]).short());
            let invite = dry_core::remote::Invite::read(&open.link).unwrap();
            assert_eq!((invite.code.as_str(), invite.port, invite.pin), ("ABCDEF", 8443, dry_core::remote::Pin([7; 32])));
            // Closed again: gone.
            shared.door().close();
            assert_eq!(call_service(&app, local(TestRequest::get().uri("/v1/pairing")).to_request()).await.status(), 410);

            // The devices: what the page lists, and nothing of a token.
            let listed = call_service(&app, local(TestRequest::get().uri("/v1/devices")).to_request()).await;
            assert_eq!(listed.status(), 200);
            let body = actix_web::test::read_body(listed).await;
            assert_eq!(body, r#"{"devices":[{"id":"d1","name":"phone","paired":1,"seen":1}]}"#.as_bytes());
            assert!(!String::from_utf8_lossy(&body).contains(&hash(TOKEN)), "the hash of a token left the server");
        });
    }

    #[test]
    fn a_local_call_reaches_the_tool_and_the_host_has_looked_before_the_answer() {
        let (shared, scripted) = shared();
        rt::System::new().block_on(async {
            let app = init_service(App::new().app_data(shared).configure(routes)).await;
            scripted.state.lock().unwrap().tool_says = Ok("shell-4: its terminal opens in the app's window, on the server page".into());
            let answered = call_service(&app, local(call()).to_request()).await;
            assert_eq!(answered.status(), 200);
            assert_eq!(read_body_json::<Done, _>(answered).await.done, "shell-4: its terminal opens in the app's window, on the server page");
            assert_eq!(scripted.asked(), [r#"call start_session {"kind":"shell","folder":"/tmp"}"#]);
            assert_eq!(scripted.state.lock().unwrap().looks, 1);

            // A tool that refuses: its own sentence, and the host looks all the same.
            scripted.state.lock().unwrap().tool_says = Err("fish: not a session kind there is (shell, claude, codex)".into());
            let refused = call_service(&app, local(call()).to_request()).await;
            assert_eq!(refused.status(), 409);
            let problem: Problem = read_body_json(refused).await;
            assert_eq!((problem.code, problem.error.as_str()), (Code::Refused, "fish: not a session kind there is (shell, claude, codex)"));
            assert_eq!(scripted.state.lock().unwrap().looks, 2);

            // A tool named with no arguments is called with none.
            let bare = local(TestRequest::post().uri("/v1/call").set_json(json!({ "tool": "disconnect" })));
            assert_eq!(call_service(&app, bare.to_request()).await.status(), 409);
            assert_eq!(scripted.asked().last().map(String::as_str), Some("call disconnect null"));
            // A body that names more than a tool and its arguments does not read.
            let more = local(TestRequest::post().uri("/v1/call").set_json(json!({ "tool": "serve", "as": "root" })));
            assert_eq!(call_service(&app, more.to_request()).await.status(), 400);
        });
    }

    #[test]
    fn a_wait_for_text_returns_when_the_screen_shows_it_and_times_out_when_it_does_not() {
        let (shared, scripted) = shared();
        rt::System::new().block_on(async {
            let app = init_service(App::new().app_data(shared).configure(routes)).await;
            // Not shown, and no time to wait: timed out at once.
            let none: Waited = read_body_json(call_service(&app, local(wait_for("it-is-42", 0.0)).to_request()).await).await;
            assert_eq!(none, Waited::TimedOut);
            // Not shown within the time given.
            let began = Instant::now();
            let late: Waited = read_body_json(call_service(&app, local(wait_for("it-is-42", 0.15)).to_request()).await).await;
            assert_eq!(late, Waited::TimedOut);
            assert!(began.elapsed() >= Duration::from_millis(150), "{:?}", began.elapsed());

            // Written from another thread while the wait is on: it returns
            // then, long before its time is up.
            let writer = Arc::clone(&scripted);
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(30));
                writer.writes(b"$ echo it-is-$((40+2))\r\nit-is-42\r\n");
            });
            let began = Instant::now();
            let shown: Waited = read_body_json(call_service(&app, local(wait_for("it-is-42", 30.0)).to_request()).await).await;
            assert!(matches!(&shown, Waited::Matched { text } if text.ends_with("it-is-42")), "{shown:?}");
            assert!(began.elapsed() < Duration::from_secs(10), "{:?}", began.elapsed());

            // What can never be so is refused at once, by the app.
            let unknown = local(TestRequest::post().uri("/v1/wait").set_json(json!({ "id": "shell-9", "until": "ended", "seconds": 5 })));
            assert_eq!(call_service(&app, unknown.to_request()).await.status(), 404);
            let negative = local(wait_for("x", -1.0));
            assert_eq!(call_service(&app, negative.to_request()).await.status(), 400);
        });
    }

    #[test]
    fn a_wait_lasts_what_was_asked_and_ten_minutes_at_most() {
        assert_eq!(at_most(0.0), Ok(Duration::ZERO));
        assert_eq!(at_most(1.5), Ok(Duration::from_millis(1500)));
        assert_eq!(at_most(1e12), Ok(Duration::from_secs(600)));
        for no_number in [-0.5, f64::NAN] {
            assert_eq!(at_most(no_number).unwrap_err().code, Code::BadRequest);
        }
    }
}
