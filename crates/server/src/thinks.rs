//! The routes by which a paired device has this machine think for it: the
//! programs and model servers here (`dry_core::remote`, `thinks.rs`, has
//! the messages). The server knows none of them: it asks the app (`Thinks`).
//!
//! ```text
//!   GET  /v1/thinks                   any paired device ─► Thinks::programs
//!   GET  /v1/thinks/servers           any paired device ─► Thinks::servers
//!   POST /v1/thinks/allow             the remote control ─► Thinks::allow (the very line shown)
//!   POST /v1/thinks/chat/completions  the remote control ─► Thinks::ask ─► pieces, and signs of life between
//!                                        the device goes away ─► the asking ends, and the program with it
//! ```

use crate::grants::Wants;
use crate::guard::{self, Caller};
use crate::routes::{MOST_BODY_WAIT, answer, problem_response, read_json, read_json_within};
use crate::shared::Shared;
use actix_web::http::header::CACHE_CONTROL;
use actix_web::rt::time::sleep;
use actix_web::web::{self, Bytes, Data, Payload};
use actix_web::{HttpRequest, HttpResponse};
use dry_core::remote::{AllowThinker, Code, Done, PING, Problem, Thinker, Thinkers};
use futures_util::stream::unfold;
use serde_json::Value;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

/// The largest request taken: a long conversation, with a picture.
const MOST_ASKED: usize = 24 * 1024 * 1024;

/// How often a waiting stream looks for the next piece.
const LOOK_EVERY: Duration = Duration::from_millis(40);

/// How often a quiet stream says that it is still there: a program may think for long. It is also how soon a
/// device that went away is noticed.
const QUIET: Duration = Duration::from_secs(3);

/// What the app answers for the machine it runs on.
pub trait Thinks: Send + Sync {
    /// The programs the app knows, there or not: this may take a few seconds.
    fn programs(&self) -> Vec<Thinker>;
    /// The models of the servers beside it, looked for now.
    fn servers(&self) -> Vec<Thinker>;
    /// Keep the person's yes to one, if `line` is still its line.
    fn allow(&self, name: &str, line: &str) -> Result<String, Problem>;
    /// Ask one: the pieces of its answer, each a whole event, until the channel closes; or, unless the request
    /// says `stream`, the one JSON text it is. `gone` is set when
    /// nobody waits any more; then it is stopped.
    fn ask(&self, request: Value, gone: Arc<AtomicBool>) -> Result<Receiver<String>, Problem>;
}

/// A server whose app has nothing that thinks.
pub struct NoThinks;

impl Thinks for NoThinks {
    fn programs(&self) -> Vec<Thinker> {
        Vec::new()
    }

    fn servers(&self) -> Vec<Thinker> {
        Vec::new()
    }

    fn allow(&self, name: &str, _line: &str) -> Result<String, Problem> {
        Err(Problem::new(Code::NotFound, format!("{name}: nothing thinks here.")))
    }

    fn ask(&self, _request: Value, _gone: Arc<AtomicBool>) -> Result<Receiver<String>, Problem> {
        Err(Problem::new(Code::NotFound, "Nothing thinks here."))
    }
}

pub fn table(config: &mut web::ServiceConfig) {
    config
        .route("/v1/thinks", web::get().to(get_programs))
        .route("/v1/thinks/servers", web::get().to(get_servers))
        .route("/v1/thinks/allow", web::post().to(post_allow))
        .route("/v1/thinks/chat/completions", web::post().to(post_ask));
}

async fn get_programs(request: HttpRequest, shared: Data<Shared>) -> HttpResponse {
    listed(request, shared, |thinks| thinks.programs()).await
}

async fn get_servers(request: HttpRequest, shared: Data<Shared>) -> HttpResponse {
    listed(request, shared, |thinks| thinks.servers()).await
}

async fn listed(request: HttpRequest, shared: Data<Shared>, look: fn(&dyn Thinks) -> Vec<Thinker>) -> HttpResponse {
    let may_use = match guard::caller(&request, &shared) {
        Ok(Caller::Device(device)) => shared.asks(&device, Wants::WorkAsYou).is_ok(),
        Ok(Caller::Local) => true,
        Err(problem) => return problem_response(problem),
    };
    let (computer, thinks) = (shared.name.clone(), Arc::clone(&shared.thinks));
    // (`block`: on a thread where waiting holds up no other request.)
    let listed = web::block(move || look(thinks.as_ref())).await;
    answer(listed.map(|thinkers| Thinkers { computer, may_use, thinkers }).map_err(|why| Problem::new(Code::Internal, why.to_string())))
}

async fn post_allow(request: HttpRequest, shared: Data<Shared>, body: Payload) -> HttpResponse {
    if let Err(problem) = may_use(&request, &shared) {
        return problem_response(problem);
    }
    match read_json::<AllowThinker>(&request, body).await {
        Ok(asked) => answer(shared.thinks.allow(&asked.name, &asked.line).map(|done| Done { done })),
        Err(problem) => problem_response(problem),
    }
}

async fn post_ask(request: HttpRequest, shared: Data<Shared>, body: Payload) -> HttpResponse {
    // (Before a large body is read.)
    if let Err(problem) = may_use(&request, &shared) {
        return problem_response(problem);
    }
    let asked = match read_json_within::<Value>(&request, body, MOST_ASKED, MOST_BODY_WAIT).await {
        Ok(asked) => asked,
        Err(problem) => return problem_response(problem),
    };
    let waits = Waits(Arc::default());
    // (Asked for the answer in one piece, it is one JSON text, and blank lines before it say nothing.)
    let (kind, sign) = if asked["stream"] == true { ("text/event-stream", PING) } else { ("application/json", "\n") };
    match shared.thinks.ask(asked, Arc::clone(&waits.0)) {
        Ok(pieces) => HttpResponse::Ok().content_type(kind).insert_header((CACHE_CONTROL, "no-cache")).streaming(unfold((pieces, waits, Instant::now(), sign), next)),
        Err(problem) => problem_response(problem),
    }
}

/// Only a device with all the person's rights here.
fn may_use(request: &HttpRequest, shared: &Shared) -> Result<(), Problem> {
    let device = guard::device(request, shared.devices.as_ref())?;
    shared.asks(&device, Wants::WorkAsYou)
}

/// The device waits for as long as this is held: the stream drops it when the connection is gone.
struct Waits(Arc<AtomicBool>);

impl Drop for Waits {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

type Waiting = (Receiver<String>, Waits, Instant, &'static str);

async fn next((pieces, waits, said, sign): Waiting) -> Option<(Result<Bytes, actix_web::Error>, Waiting)> {
    loop {
        match pieces.try_recv() {
            Ok(piece) => return Some((Ok(Bytes::from(piece)), (pieces, waits, Instant::now(), sign))),
            Err(TryRecvError::Disconnected) => return None,
            Err(TryRecvError::Empty) if said.elapsed() >= QUIET => return Some((Ok(Bytes::from_static(sign.as_bytes())), (pieces, waits, Instant::now(), sign))),
            Err(TryRecvError::Empty) => sleep(LOOK_EVERY).await,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::{Device, Devices as _, MemoryDevices};
    use crate::pairing;
    use crate::shared::Fixed;
    use dry_core::instances::fixture::Still;
    use actix_web::body::to_bytes;
    use actix_web::test::{TestRequest, call_service, init_service};
    use dry_core::remote::Grant;
    use std::sync::Mutex;
    use std::sync::mpsc::channel;

    /// One that answers in two pieces, and then says whether it was let go.
    #[derive(Default)]
    struct One {
        agreed: Mutex<Vec<String>>,
        gone: Mutex<Option<Arc<AtomicBool>>>,
    }

    impl Thinks for One {
        fn programs(&self) -> Vec<Thinker> {
            vec![Thinker { name: "one".into(), there: true, ..Thinker::default() }]
        }

        fn servers(&self) -> Vec<Thinker> {
            Vec::new()
        }

        fn allow(&self, name: &str, line: &str) -> Result<String, Problem> {
            self.agreed.lock().unwrap().push(format!("{name} {line}"));
            Ok("yes".into())
        }

        fn ask(&self, request: Value, gone: Arc<AtomicBool>) -> Result<Receiver<String>, Problem> {
            let (tell, told) = channel();
            tell.send(format!("data: {}\n\n", request["model"])).unwrap();
            tell.send("data: [DONE]\n\n".to_string()).unwrap();
            *self.gone.lock().unwrap() = Some(gone);
            Ok(told)
        }
    }

    #[test]
    fn any_paired_device_sees_them_and_only_the_remote_control_uses_them() {
        actix_web::rt::System::new().block_on(seen_by_all_and_used_by_one());
    }

    async fn seen_by_all_and_used_by_one() {
        let devices = Arc::new(MemoryDevices::new());
        for (id, grant) in [("d1", None), ("d2", Some(Grant::Watch)), ("d3", Some(Grant::Control))] {
            let device = Device { id: id.into(), name: id.into(), hash: pairing::hash(id), paired: 1, seen: 1, remote: grant.is_some(), grant };
            devices.add(device).unwrap();
        }
        let one = Arc::new(One::default());
        // (Every switch is on: none of them lets anybody do this.)
        let shared = Shared::new("Studio Mac", Arc::new(Still::new(vec![])), devices, Arc::new(Fixed { may_start: true })).with_thinks(one.clone());
        let app = init_service(actix_web::App::new().app_data(Data::new(shared)).configure(table)).await;
        let bearer = |id: &str| ("authorization", format!("Bearer {}", id));

        assert_eq!(call_service(&app, TestRequest::get().uri("/v1/thinks").to_request()).await.status(), 401);
        for (id, may) in [("d1", false), ("d2", false), ("d3", true)] {
            let listed = call_service(&app, TestRequest::get().uri("/v1/thinks").insert_header(bearer(id)).to_request()).await;
            let listed: Thinkers = serde_json::from_slice(&to_bytes(listed.into_body()).await.unwrap()).unwrap();
            assert_eq!((listed.computer.as_str(), listed.may_use, listed.thinkers.len()), ("Studio Mac", may, 1), "{id}");
            let allow = TestRequest::post().uri("/v1/thinks/allow").insert_header(bearer(id)).set_json(AllowThinker { name: "one".into(), line: "one -p".into() });
            assert_eq!(call_service(&app, allow.to_request()).await.status(), if may { 200 } else { 403 }, "{id}");
            let ask = TestRequest::post().uri("/v1/thinks/chat/completions").insert_header(bearer(id)).set_json(serde_json::json!({ "model": "one" }));
            let answer = call_service(&app, ask.to_request()).await;
            assert_eq!(answer.status(), if may { 200 } else { 403 }, "{id}");
            if may {
                assert_eq!(to_bytes(answer.into_body()).await.unwrap(), "data: \"one\"\n\ndata: [DONE]\n\n");
            }
        }
        assert_eq!(*one.agreed.lock().unwrap(), ["one one -p"]);
        assert!(one.gone.lock().unwrap().as_ref().unwrap().load(Ordering::Relaxed), "whoever thinks hears that nobody waits");
    }
}
