//! The routes: what a device may ask the server, one short function each.
//!
//! | method, path                    | token | sends    | 200 answer            |
//! |---------------------------------|-------|----------|-----------------------|
//! | `GET  /v1/hello`                | no    | –        | `Hello`               |
//! | `POST /v1/pair`                 | no    | `PairAsk`| `Paired`              |
//! | `POST /v1/unpair`               | yes   | `{}`     | `Done`                |
//! | `GET  /v1/instances`            | yes   | –        | `Listed`              |
//! | `GET  /v1/instances/{id}`       | yes   | –        | `Shown`               |
//! | `GET  /v1/instances/{id}/pictures` | yes | –       | the pictures its run made: a list of `Drawn`, without the bytes |
//! | `GET  /v1/instances/{id}/pictures/{key}` | yes | – | one of them, whole |
//! | `GET  /v1/instances/{id}/artifacts` | yes | –      | the texts it keeps in front of itself: `Seen` |
//! | `GET  /v1/events`               | yes   | –        | the stream of changes (`events.rs`) |
//! | `POST /v1/instances/{id}/say`   | yes   | `Words`  | `Done`                |
//! | `POST /v1/instances/{id}/stop`  | yes   | `{}`     | `Done`                |
//! | `POST /v1/instances/{id}/allow` | yes   | `Answer` | `Done`, or `409 stale` when `call` is not the one waiting, or `403 answer_off` while the app refuses answers from devices |
//! | `POST /v1/instances/{id}/again` | yes   | `{}`     | `Done`: a failed instance is tried again |
//! | `POST /v1/instances/{id}/shorten` | yes   | `{}`     | `Done`: its run is shortened to the notes its model writes |
//! | `POST /v1/instances`            | yes   | `Start`  | `Done`, or `403 start_off` while the server's switch is off |
//! | `POST /v1/quit`                 | the host's own | `{}` | `Done`: the host is asked to stop. Local only (`local.rs`): a paired device is refused, as is any page |
//!
//! The sessions' routes are in `sessions.rs`, and the four more a local
//! program alone may use (`/v1/call`, `/v1/wait`, `/v1/pairing`,
//! `/v1/devices`) in `calls.rs`, the missions' in `missions.rs`; all are in the one table below. A local program may also read what a device
//! reads here (`/v1/instances`, `/v1/instances/{id}`, `/v1/events`), as the
//! person whose machine it is. What it does, it does by calling a tool.
//!
//! `hello` says one thing more, `"local": true`, to a program on this
//! machine that sent the host's own token, and to nobody else: for every
//! other request its answer is as it always was, without the word.
//!
//! Anything refused is a 4xx or 5xx status with a `Problem`:
//! `{"error":"<a sentence>","code":"<code>"}`. A body over 64 KB is
//! `413 too_large`; a body that is not JSON is `400 bad_request`; a body
//! that has not arrived 10 s after the request began is `408 too_slow`, so
//! nobody can hold a connection open by sending nothing.
//!
//! `again` and `shorten` came after the first routes. A route and an action added, with
//! none changed, is still protocol 1: an older server answers it 404, which
//! a client shows as a refusal in a sentence.
//!
//! Every action is done in the name of the device that sent it, by its id
//! and its name (`Instances::act_from` with `Who::Device`), so the
//! instances can keep who answered.
//!
//! What a device may do is decided in one place, `grants.rs`, and asked
//! here before every action and every start: by the device's own grant
//! when the person gave it one, by the person's switches otherwise. A
//! device let in to watch only is refused every action with `403
//! watch_only`. `hello`, the list of instances and the stream of changes
//! tell a device what that device may do.
//!
//! `pair` is how a device gets its grant, and the only way: the code it
//! trades carries the grant the person chose when they opened it, on the
//! server's own machine. A device paired with such a code takes the place
//! of the remote control there was (`Devices::replace_remote`), inside the
//! door's lock, at the moment it pairs. No route changes a grant.
//!
//! Every route is in two parts. The `async fn` is what actix calls: it
//! reads the body, when there is one, and hands over to a plain function
//! of the same name, which does the work and returns `Result<answer,
//! Problem>`, so `?` refuses early.
//!
//! The server never sends CORS headers: a page of another site cannot
//! read an answer, and its JSON POSTs are refused by the browser itself.
//!
//! A request no route here takes may ask for a file of the app's own page
//! (`static_files.rs`): a `GET` or a `HEAD` of a path that is not under
//! `/v1`, while the server was given a folder of them. Every route wins
//! over a file of its name, and everything else is `404 not_found` as it
//! was before there were files.

use crate::calls;
use crate::devices::{Device, clean_name, next_id};
use crate::events;
use crate::grants;
use crate::guard::{self, Caller};
use crate::hosts;
use crate::missions;
use crate::pairing;
use crate::push;
use crate::sessions;
use crate::shared::{Shared, now, random};
use crate::static_files;
use crate::chats;
use crate::thinks;
use crate::voice;
use actix_web::body::BoxBody;
use actix_web::dev::{ServiceFactory, ServiceRequest, ServiceResponse};
use actix_web::http::StatusCode;
use actix_web::middleware::from_fn;
use actix_web::http::header::CACHE_CONTROL;
use actix_web::rt::time::timeout;
use actix_web::web::{self, Bytes, Data, Path, Payload};
use actix_web::{App, HttpMessage, HttpRequest, HttpResponse};
use dry_core::instances::{Action, Instances, Shown, Who};
use dry_core::remote::{Answer, Code, Done, Hello, Listed, PROTOCOL, PairAsk, Paired, PairedAs, Problem, Start, Words, instance_id};
use std::ops::Not;
use futures_util::{Stream, StreamExt};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// The largest request body taken, in bytes.
pub const MOST_BODY: usize = 64 * 1024;

/// The longest a request body may take to arrive.
pub const MOST_BODY_WAIT: Duration = Duration::from_secs(10);

/// How long after `quit` was answered the owner is told. The owner's stop
/// ends this server and every connection with it; by then the answer has
/// left, so whoever asked reads it.
const QUIT_AFTER: Duration = Duration::from_millis(100);

/// How long after a device was last noted as seen it is noted again: often
/// enough for the server's list, rarely enough not to save on every reconnect.
const SEEN_EVERY: u64 = 60;

/// Every route. Given to actix's `App` with `.configure(routes::table)`.
pub fn table(config: &mut web::ServiceConfig) {
    config
        .route("/v1/hello", web::get().to(get_hello))
        .route("/v1/pair", web::post().to(post_pair))
        .route("/v1/unpair", web::post().to(post_unpair))
        .route("/v1/instances", web::get().to(get_instances))
        .route("/v1/instances", web::post().to(post_start))
        .route("/v1/instances/{id}", web::get().to(get_instance))
        .route("/v1/instances/{id}/artifacts", web::get().to(get_artifacts))
        .route("/v1/instances/{id}/pictures", web::get().to(get_pictures))
        .route("/v1/instances/{id}/pictures/{key}", web::get().to(get_picture))
        .route("/v1/events", web::get().to(get_events))
        .route("/v1/instances/{id}/say", web::post().to(post_say))
        .route("/v1/instances/{id}/stop", web::post().to(post_stop))
        .route("/v1/instances/{id}/allow", web::post().to(post_allow))
        .route("/v1/instances/{id}/again", web::post().to(post_again))
        .route("/v1/instances/{id}/shorten", web::post().to(post_shorten))
        .route("/v1/quit", web::post().to(post_quit))
        .configure(sessions::table)
        .configure(calls::table)
        .configure(missions::table)
        .configure(thinks::table)
        .configure(chats::table)
        .configure(voice::table)
        .configure(push::table)
        // Whatever no route took: a file of the app's page, when the
        // server was given a folder of them, else `404 not_found` as ever.
        .default_service(web::to(static_files::serve));
}

/// The server's whole app: every route, behind the one check that is made
/// before any of them: a request that names a host which is not this
/// server's own reaches no route (`hosts.rs`). This is what listens.
// (`App<impl ServiceFactory<…>>`: an actix app of some type the compiler
// names; `wrap` changes the type, so it is not written out.)
pub fn app(shared: Data<Shared>) -> App<impl ServiceFactory<ServiceRequest, Config = (), Response = ServiceResponse<BoxBody>, Error = actix_web::Error, InitError = ()>> {
    App::new().app_data(shared).wrap(from_fn(hosts::only_own_names)).configure(table)
}

/// The body of `unpair`, `stop`, `again`, `shorten` and `quit`: an empty JSON object. Anything in it
/// is ignored.
#[derive(Deserialize)]
pub(crate) struct Nothing {}

/// What `hello` answers: who the server is, and for a local request alone
/// the word that it is one.
#[derive(Serialize)]
struct Greeting {
    // (`flatten`: the fields of `Hello` are written as this answer's own,
    // so the answer is `Hello`'s JSON with at most one field more.)
    #[serde(flatten)]
    hello: Hello,
    // (`skip_serializing_if`: left out when false, so every other request
    // reads exactly what it read before there was a local one.)
    #[serde(skip_serializing_if = "Not::not")]
    local: bool,
}

// (async fn: actix calls handlers this way. The only waiting in this file
// is for a request body to arrive, in `read_json`; the work itself never waits.)
//
// (Extractor arguments: actix fills each argument from the request by its
// type. `HttpRequest` is the request's line and headers; `Data<Shared>` is
// the one shared object; `Path<String>` is `{id}` from the path; `Payload`
// is the body, still to be read, which `read_json` does.)

async fn get_hello(request: HttpRequest, shared: Data<Shared>) -> HttpResponse {
    answer(hello(&request, &shared))
}

async fn post_pair(request: HttpRequest, shared: Data<Shared>, body: Payload) -> HttpResponse {
    match read_json::<PairAsk>(&request, body).await {
        Ok(asked) => answer(pair(&request, &shared, asked)),
        Err(problem) => problem_response(problem),
    }
}

async fn post_unpair(request: HttpRequest, shared: Data<Shared>, body: Payload) -> HttpResponse {
    match read_json::<Nothing>(&request, body).await {
        Ok(_) => answer(unpair(&request, &shared)),
        Err(problem) => problem_response(problem),
    }
}

async fn get_instances(request: HttpRequest, shared: Data<Shared>) -> HttpResponse {
    answer(instances(&request, &shared))
}

async fn get_instance(request: HttpRequest, shared: Data<Shared>, id: Path<String>) -> HttpResponse {
    answer(instance(&request, &shared, &id))
}

async fn get_artifacts(request: HttpRequest, shared: Data<Shared>, id: Path<String>) -> HttpResponse {
    let seen = |instances: &dyn Instances, id: &str| Ok(instances.artifacts(id));
    answer(in_its_folder(&request, &shared, &id, seen).await)
}

async fn get_pictures(request: HttpRequest, shared: Data<Shared>, id: Path<String>) -> HttpResponse {
    let drawn = |instances: &dyn Instances, id: &str| Ok(instances.drawn(id));
    answer(in_its_folder(&request, &shared, &id, drawn).await)
}

async fn get_picture(request: HttpRequest, shared: Data<Shared>, path: Path<(String, String)>) -> HttpResponse {
    let (id, key) = path.into_inner();
    let one = move |instances: &dyn Instances, id: &str| instances.drawn_one(id, &key).ok_or_else(|| Problem::new(Code::NotFound, "That picture is not there."));
    answer(in_its_folder(&request, &shared, &id, one).await)
}

/// What is asked of an instance's folder, by who may read the instance.
/// Its folder is looked through on a thread kept for work that waits.
async fn in_its_folder<T: Send + 'static>(request: &HttpRequest, shared: &Shared, id: &str, ask: impl FnOnce(&dyn Instances, &str) -> Result<T, Problem> + Send + 'static) -> Result<T, Problem> {
    let shown = instance(request, shared, id)?;
    let instances = shared.instances.clone();
    let asked = web::block(move || ask(instances.as_ref(), &shown.instance.id)).await;
    asked.unwrap_or_else(|_| Err(Problem::new(Code::Internal, "The folder could not be looked through.")))
}

async fn get_events(request: HttpRequest, shared: Data<Shared>) -> HttpResponse {
    match stream(&request, shared) {
        Ok(response) => response,
        Err(problem) => problem_response(problem),
    }
}

async fn post_say(request: HttpRequest, shared: Data<Shared>, id: Path<String>, body: Payload) -> HttpResponse {
    match read_json::<Words>(&request, body).await {
        Ok(said) => answer(act(&request, &shared, &id, |id| Action::Say { id, words: said.words })),
        Err(problem) => problem_response(problem),
    }
}

async fn post_stop(request: HttpRequest, shared: Data<Shared>, id: Path<String>, body: Payload) -> HttpResponse {
    match read_json::<Nothing>(&request, body).await {
        Ok(_) => answer(act(&request, &shared, &id, |id| Action::Stop { id })),
        Err(problem) => problem_response(problem),
    }
}

async fn post_allow(request: HttpRequest, shared: Data<Shared>, id: Path<String>, body: Payload) -> HttpResponse {
    match read_json::<Answer>(&request, body).await {
        Ok(answered) => answer(act(&request, &shared, &id, |id| Action::Allow { id, call: answered.call, yes: answered.yes })),
        Err(problem) => problem_response(problem),
    }
}

async fn post_again(request: HttpRequest, shared: Data<Shared>, id: Path<String>, body: Payload) -> HttpResponse {
    match read_json::<Nothing>(&request, body).await {
        Ok(_) => answer(act(&request, &shared, &id, |id| Action::Again { id })),
        Err(problem) => problem_response(problem),
    }
}

async fn post_shorten(request: HttpRequest, shared: Data<Shared>, id: Path<String>, body: Payload) -> HttpResponse {
    match read_json::<Nothing>(&request, body).await {
        Ok(_) => answer(act(&request, &shared, &id, |id| Action::Shorten { id })),
        Err(problem) => problem_response(problem),
    }
}

async fn post_start(request: HttpRequest, shared: Data<Shared>, body: Payload) -> HttpResponse {
    match read_json::<Start>(&request, body).await {
        Ok(asked) => answer(start(&request, &shared, asked)),
        Err(problem) => problem_response(problem),
    }
}

async fn post_quit(request: HttpRequest, shared: Data<Shared>, body: Payload) -> HttpResponse {
    match read_json::<Nothing>(&request, body).await {
        Ok(_) => answer(quit(&request, shared)),
        Err(problem) => problem_response(problem),
    }
}

/// What a request no route takes is answered, when no file is either.
pub(crate) fn no_route_response() -> HttpResponse {
    problem_response(Problem::new(Code::NotFound, "This server has no such route. Routes start with /v1/."))
}

/// Who the server is, whether the request carried a token it knows, and
/// whether it is a local one.
fn hello(request: &HttpRequest, shared: &Shared) -> Result<Greeting, Problem> {
    guard::origin(request)?;
    let device = guard::known(request, shared.devices.as_ref());
    // A paired device is told what that device may do; anybody else, how
    // the person's switch stands.
    let may_start = match &device {
        Some(device) => shared.allowed(device).start_instances,
        None => shared.may_start(),
    };
    let hello = Hello { protocol: PROTOCOL, name: shared.name.clone(), paired: device.is_some(), may_start };
    Ok(Greeting { hello, local: guard::is_local(request, shared) })
}

/// A program on this machine asks the host to stop. The answer goes first;
/// the owner is told a moment after (`QUIT_AFTER`).
fn quit(request: &HttpRequest, shared: Data<Shared>) -> Result<Done, Problem> {
    guard::local(request, &shared)?;
    // (`rt::spawn`: a task on the server's own loop, which runs once this
    // request has been answered. `async move`: it takes `shared` with it.)
    actix_web::rt::spawn(async move {
        actix_web::rt::time::sleep(QUIT_AFTER).await;
        shared.owner.quit();
    });
    Ok(Done { done: "The host stops.".to_string() })
}

/// Trade the code the server shows for a token, and add the device: as an
/// ordinary one, or, when the code carries a grant, as the one remote
/// control with that grant, in the place of the one there was.
fn pair(request: &HttpRequest, shared: &Shared, asked: PairAsk) -> Result<PairedAs, Problem> {
    guard::origin(request)?;
    let now = now();
    let fresh = random::<6>()?;
    let token_bytes = random::<32>()?;
    // The door stays locked until the device is added, so two devices
    // pairing at once cannot both use one code, nor get one id. Holding the
    // lock across the save is on purpose: the window's next read of the
    // code waits for it.
    let mut door = shared.door();
    let before = door.code(now).map(str::to_string);
    // What the open code gives whoever trades it. Read before the try,
    // which uses the code up, and under the same lock: so it is the grant
    // of the very code that is tried. A request carries none of its own.
    let grant = door.carries(now);
    let tried = door.try_code(&asked.code, now, fresh);
    // A new code after the fifth wrong try, none after the twentieth, or
    // one used up: the app shows the code really open. (Told while the
    // door is locked; telling only sends a word, and waits on nothing.)
    if door.code(now) != before.as_deref() {
        shared.owner.code_changed();
    }
    tried?;
    let (token, hash) = pairing::token(token_bytes);
    let id = next_id(&shared.devices.list(), shared.devices.highest_given());
    let remote = grant.is_some();
    let device = Device { id: id.clone(), name: clean_name(&asked.device), hash, paired: now, seen: now, remote, grant };
    // Still inside the door's lock: the remote control there was is cut
    // off by the same change that lets this one in, and by nothing before
    // it. A code that was only shown, or tried wrong, replaced nobody.
    let let_in = match remote {
        true => shared.devices.replace_remote(device),
        false => shared.devices.add(device),
    };
    let_in.map_err(|why| Problem::new(Code::Internal, why))?;
    Ok(PairedAs { paired: Paired { token, device: id, name: shared.name.clone(), protocol: PROTOCOL }, remote, grant })
}

/// The device forgets itself on the server.
fn unpair(request: &HttpRequest, shared: &Shared) -> Result<Done, Problem> {
    let device = guard::device(request, shared.devices.as_ref())?;
    shared.devices.forget(&device.id).map_err(|why| Problem::new(Code::Internal, why))?;
    Ok(Done { done: "This device is forgotten.".to_string() })
}

/// Every instance as a card.
fn instances(request: &HttpRequest, shared: &Shared) -> Result<Listed, Problem> {
    let may_start = match guard::caller(request, shared)? {
        Caller::Device(device) => shared.allowed(&device).start_instances,
        Caller::Local => shared.may_start(),
    };
    Ok(Listed { instances: shared.instances.list(), may_start })
}

/// One instance with its whole run.
fn instance(request: &HttpRequest, shared: &Shared, id: &str) -> Result<Shown, Problem> {
    guard::caller(request, shared)?;
    let id = instance_id(id)?;
    shared.instances.open(id).ok_or_else(|| Problem::new(Code::NotFound, format!("No instance has the id {id}.")))
}

/// The stream of changes for this device. Opening it is when a device
/// counts as seen; it is noted at most once a minute, so a device that
/// reconnects often does not make the server save its list each time. A
/// local program is no device: nothing is noted of it.
fn stream(request: &HttpRequest, shared: Data<Shared>) -> Result<HttpResponse, Problem> {
    let caller = guard::caller(request, &shared)?;
    if let Caller::Device(device) = &caller {
        let now = now();
        if now.saturating_sub(device.seen) >= SEEN_EVERY {
            shared.devices.seen(&device.id, now);
        }
    }
    let body = events::stream(shared, caller);
    Ok(HttpResponse::Ok().content_type("text/event-stream").insert_header((CACHE_CONTROL, "no-cache")).streaming(body))
}

/// Do one thing to one instance: the action is made from the checked id.
// (`impl FnOnce(String) -> Action`: a small function passed in, as a Java
// lambda `Function<String, Action>`, called once with the id.)
fn act(request: &HttpRequest, shared: &Shared, id: &str, action: impl FnOnce(String) -> Action) -> Result<Done, Problem> {
    let device = guard::device(request, shared.devices.as_ref())?;
    let id = instance_id(id)?;
    let action = action(id.to_string());
    shared.asks(&device, grants::wanted_by(&action))?;
    let done = shared.instances.act_from(action, &sent_by(&device))?;
    Ok(Done { done })
}

/// Start a new instance, when this device may: by its grant, or, without
/// one, while the server's switch allows it. The server makes its folder;
/// only the remote control may name one of the person's.
fn start(request: &HttpRequest, shared: &Shared, asked: Start) -> Result<Done, Problem> {
    let device = guard::device(request, shared.devices.as_ref())?;
    let action = Action::Start { engine: asked.engine, words: asked.words, begin: asked.begin };
    shared.asks(&device, grants::wanted_by(&action))?;
    let done = shared.instances.act_from(action, &sent_by(&device))?;
    Ok(Done { done })
}

/// Who an action from a paired device is kept as: its id and its name.
fn sent_by(device: &Device) -> Who {
    Who::Device { id: device.id.clone(), name: device.name.clone() }
}

/// The request body read as `T`: sent as JSON, at most `MOST_BODY` bytes,
/// and whole within `MOST_BODY_WAIT`.
// (`T: DeserializeOwned`: any message type that reads from JSON, as a Java
// generic method `<T> T readJson(...)`.)
pub(crate) async fn read_json<T: DeserializeOwned>(request: &HttpRequest, body: Payload) -> Result<T, Problem> {
    read_json_within(request, body, MOST_BODY, MOST_BODY_WAIT).await
}

/// As `read_json`, for the one route whose body may be larger: at most
/// `most` bytes (`sessions::MOST_KEYS_BODY`, for what is typed).
pub(crate) async fn read_json_within<T: DeserializeOwned>(request: &HttpRequest, body: Payload, most: usize, wait: Duration) -> Result<T, Problem> {
    if request.content_type() != "application/json" {
        return Err(Problem::new(Code::BadRequest, "Send the body as JSON, with content-type: application/json."));
    }
    let bytes = read_within(body, wait, most).await?;
    serde_json::from_slice(&bytes).map_err(|why| Problem::new(Code::BadRequest, format!("The body does not read: {why}")))
}

/// Every byte of a body of at most `most` bytes, if all of it arrives
/// within `wait`.
// (`.await`: pause here until the bytes come, without holding the thread;
// other requests are served meanwhile.)
async fn read_within<E: std::fmt::Display>(body: impl Stream<Item = Result<Bytes, E>> + Unpin, wait: Duration, most: usize) -> Result<Vec<u8>, Problem> {
    match timeout(wait, read_all(body, most)).await {
        Ok(read) => read,
        Err(_) => Err(Problem::new(Code::TooSlow, format!("The body did not arrive within {} seconds.", wait.as_secs()))),
    }
}

/// Every byte of a body, refused once it passes `most`.
async fn read_all<E: std::fmt::Display>(mut body: impl Stream<Item = Result<Bytes, E>> + Unpin, most: usize) -> Result<Vec<u8>, Problem> {
    let mut bytes = Vec::new();
    // (`body.next().await`: the next piece of the body as it arrives; `None` once it is all here.)
    while let Some(piece) = body.next().await {
        let piece = piece.map_err(|why| Problem::new(Code::BadRequest, format!("The body could not be read: {why}")))?;
        if bytes.len() + piece.len() > most {
            return Err(Problem::new(Code::TooLarge, format!("The body is larger than {} KB.", most / 1024)));
        }
        bytes.extend_from_slice(&piece);
    }
    Ok(bytes)
}

/// A route's result as a response: the answer as JSON, or the refusal.
// (`T: Serialize`: any message type that writes as JSON, as a Java generic
// method `<T> HttpResponse answer(Result<T> result)`.)
pub(crate) fn answer<T: Serialize>(result: Result<T, Problem>) -> HttpResponse {
    match result {
        Ok(value) => HttpResponse::Ok().json(value),
        Err(problem) => problem_response(problem),
    }
}

/// A refusal as a response: its code's status, and the problem as JSON.
pub(crate) fn problem_response(problem: Problem) -> HttpResponse {
    let status = StatusCode::from_u16(problem.code.status()).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    HttpResponse::build(status).json(problem)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::{Devices, MemoryDevices};
    use crate::pairing::hash;
    use actix_web::body::to_bytes;
    use actix_web::test::{TestRequest, call_service, init_service, read_body_json};
    use actix_web::{App, rt};
    use dry_core::instances::fixture::{Still, asking};
    use serde_json::json;
    use std::sync::Arc;

    const TOKEN: &str = "token-of-d1";

    /// A server's shared state with the fixture instance `i1`, and one
    /// device `d1` paired with `TOKEN`.
    fn shared(may_start: bool) -> (Data<Shared>, Arc<Still>, Arc<MemoryDevices>) {
        let still = Arc::new(Still::new(vec![asking()]));
        let devices = Arc::new(MemoryDevices::new());
        let d1 = Device { id: "d1".into(), name: "phone".into(), hash: hash(TOKEN), paired: 1, seen: 1, remote: false, grant: None };
        devices.add(d1).unwrap();
        let shared = Shared::new("Studio Mac", still.clone(), devices.clone(), Arc::new(crate::Fixed { may_start }));
        (Data::new(shared), still, devices)
    }

    fn bearer() -> (&'static str, String) {
        ("authorization", format!("Bearer {TOKEN}"))
    }

    #[test]
    fn hello_needs_no_token_and_says_whether_one_was_sent() {
        let (shared, _, _) = shared(false);
        rt::System::new().block_on(async {
            let app = init_service(App::new().app_data(shared).configure(table)).await;
            let alone: Hello = read_body_json(call_service(&app, TestRequest::get().uri("/v1/hello").to_request()).await).await;
            assert_eq!(alone, Hello { protocol: 1, name: "Studio Mac".into(), paired: false, may_start: false });
            let with_token = TestRequest::get().uri("/v1/hello").insert_header(bearer()).to_request();
            let known: Hello = read_body_json(call_service(&app, with_token).await).await;
            assert!(known.paired);
        });
    }

    /// The token of the host's own file, in these tests.
    const LOCAL: &str = "the-hosts-own-token";

    /// An owner that counts how often it was asked to stop its host.
    struct Stopping {
        asked: std::sync::atomic::AtomicUsize,
    }

    impl crate::Owner for Stopping {
        fn may_start(&self) -> bool {
            false
        }

        fn code_changed(&self) {}

        fn quit(&self) {
            self.asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
    }

    /// As `shared`, for a server that listens on port 8443 and lets in a
    /// program on this machine that holds `LOCAL`; with its owner.
    fn shared_with_a_local_token() -> (Data<Shared>, Arc<Stopping>) {
        let owner = Arc::new(Stopping { asked: std::sync::atomic::AtomicUsize::new(0) });
        let devices = Arc::new(MemoryDevices::new());
        devices.add(Device { id: "d1".into(), name: "phone".into(), hash: hash(TOKEN), paired: 1, seen: 1, remote: false, grant: None }).unwrap();
        let shared = Shared::new("Studio Mac", Arc::new(Still::new(vec![asking()])), devices, owner.clone()).reached_locally(Some(crate::Local::of(LOCAL)));
        shared.listens_on(8443);
        (Data::new(shared), owner)
    }

    /// A request as a program on this machine sends it: from this machine's
    /// own address, to its own name.
    fn from_here(request: TestRequest) -> TestRequest {
        request.peer_addr("127.0.0.1:50000".parse().unwrap()).insert_header(("host", "127.0.0.1:8443"))
    }

    fn local_token() -> (&'static str, String) {
        ("authorization", format!("Bearer {LOCAL}"))
    }

    /// What `hello` answers this request, as the text sent.
    fn hello_said(request: TestRequest) -> String {
        let (shared, _) = shared_with_a_local_token();
        rt::System::new().block_on(async {
            let app = init_service(App::new().app_data(shared).configure(table)).await;
            let answered = call_service(&app, request.uri("/v1/hello").to_request()).await;
            assert_eq!(answered.status(), 200);
            let Ok(body) = to_bytes(answered.into_body()).await else { panic!("hello did not read") };
            String::from_utf8_lossy(&body).to_string()
        })
    }

    /// `hello` as it was before there was a local request: these four
    /// fields, in this order, and nothing else.
    const HELLO_AS_IT_WAS: &str = r#"{"protocol":1,"name":"Studio Mac","paired":false,"may_start":false}"#;

    #[test]
    fn hello_says_local_to_a_local_request_and_is_as_it_was_for_every_other() {
        assert_eq!(hello_said(TestRequest::get()), HELLO_AS_IT_WAS);
        assert_eq!(hello_said(from_here(TestRequest::get())), HELLO_AS_IT_WAS);
        // A paired device is paired, and never local: not even from this machine.
        let paired = hello_said(from_here(TestRequest::get()).insert_header(bearer()));
        assert_eq!(paired, r#"{"protocol":1,"name":"Studio Mac","paired":true,"may_start":false}"#);
        // A local request is local, and needs no pairing.
        let local = hello_said(from_here(TestRequest::get()).insert_header(local_token()));
        assert_eq!(local, r#"{"protocol":1,"name":"Studio Mac","paired":false,"may_start":false,"local":true}"#);
    }

    #[test]
    fn a_request_from_another_machine_is_not_local_even_with_the_token() {
        let far = TestRequest::get().peer_addr("192.168.1.30:50000".parse().unwrap()).insert_header(("host", "127.0.0.1:8443")).insert_header(local_token());
        assert_eq!(hello_said(far), HELLO_AS_IT_WAS);
        // No address known for the connection: not this machine's.
        let unknown = TestRequest::get().insert_header(("host", "127.0.0.1:8443")).insert_header(local_token());
        assert_eq!(hello_said(unknown), HELLO_AS_IT_WAS);
    }

    #[test]
    fn a_request_that_names_another_host_is_not_local_even_with_the_token() {
        let here = || TestRequest::get().peer_addr("127.0.0.1:50000".parse().unwrap()).insert_header(local_token());
        assert_eq!(hello_said(here().insert_header(("host", "evil.example:8443"))), HELLO_AS_IT_WAS);
        assert_eq!(hello_said(here().insert_header(("host", "127.0.0.1:9000"))), HELLO_AS_IT_WAS);
        assert_eq!(hello_said(here()), HELLO_AS_IT_WAS, "no host named at all");
        // The other name this machine has for itself is as good.
        assert!(hello_said(here().insert_header(("host", "localhost:8443"))).ends_with(r#""local":true}"#));
    }

    #[test]
    fn a_request_with_an_origin_is_never_local_whatever_else_it_carries() {
        // A page of this very server: it passes the `Origin` rule, so hello
        // answers it, and it carries everything a local request does.
        let page = from_here(TestRequest::get()).insert_header(local_token()).insert_header(("origin", "https://127.0.0.1:8443"));
        assert_eq!(hello_said(page), HELLO_AS_IT_WAS);
    }

    #[test]
    fn a_request_without_the_hosts_token_is_not_local() {
        assert_eq!(hello_said(from_here(TestRequest::get()).insert_header(("authorization", "Bearer another-token"))), HELLO_AS_IT_WAS);
        // The token goes in the header only: one in the address counts for nothing.
        let (shared, _) = shared_with_a_local_token();
        rt::System::new().block_on(async {
            let app = init_service(App::new().app_data(shared).configure(table)).await;
            let in_the_address = from_here(TestRequest::get()).uri(&format!("/v1/hello?token={LOCAL}")).to_request();
            let said: serde_json::Value = read_body_json(call_service(&app, in_the_address).await).await;
            assert_eq!(said.get("local"), None);
        });
    }

    #[test]
    fn quit_is_refused_to_a_paired_device_and_to_a_page_and_a_local_request_stops_the_host() {
        let (shared, owner) = shared_with_a_local_token();
        let asked = || owner.asked.load(std::sync::atomic::Ordering::SeqCst);
        rt::System::new().block_on(async {
            let app = init_service(App::new().app_data(shared).configure(table)).await;
            let quit = || TestRequest::post().uri("/v1/quit").set_json(json!({}));
            // A paired device, from the home network and from this machine itself.
            let device = quit().peer_addr("192.168.1.30:50000".parse().unwrap()).insert_header(("host", "192.168.1.20:8443")).insert_header(bearer());
            let refused = call_service(&app, device.to_request()).await;
            assert_eq!(refused.status(), 401);
            let problem: Problem = read_body_json(refused).await;
            assert_eq!(problem.code, Code::NotPaired);
            assert!(problem.error.starts_with("Only a program on the server's own machine"), "{}", problem.error);
            assert_eq!(call_service(&app, from_here(quit()).insert_header(bearer()).to_request()).await.status(), 401);
            // Nobody at all, and the token from another machine.
            assert_eq!(call_service(&app, from_here(quit()).to_request()).await.status(), 401);
            let far = quit().peer_addr("192.168.1.30:50000".parse().unwrap()).insert_header(("host", "127.0.0.1:8443")).insert_header(local_token());
            assert_eq!(call_service(&app, far.to_request()).await.status(), 401);
            // A page, even this server's own, even with the token.
            let page = from_here(quit()).insert_header(local_token()).insert_header(("origin", "https://127.0.0.1:8443"));
            let refused = call_service(&app, page.to_request()).await;
            assert_eq!(refused.status(), 403);
            assert_eq!(read_body_json::<Problem, _>(refused).await.code, Code::OriginRefused);
            assert_eq!(asked(), 0, "nobody refused reached the owner");

            let local = call_service(&app, from_here(quit()).insert_header(local_token()).to_request()).await;
            assert_eq!(local.status(), 200);
            assert_eq!(read_body_json::<Done, _>(local).await.done, "The host stops.");
            // The answer first: the owner is told a moment after it.
            assert_eq!(asked(), 0);
            rt::time::sleep(QUIT_AFTER * 3).await;
            assert_eq!(asked(), 1);
        });
    }

    #[test]
    fn a_local_program_reads_what_a_device_reads_and_acts_only_by_calling_a_tool() {
        let (shared, _) = shared_with_a_local_token();
        rt::System::new().block_on(async {
            let app = init_service(App::new().app_data(shared).configure(table)).await;
            let local = |request: TestRequest| from_here(request).insert_header(local_token());
            let listed: Listed = read_body_json(call_service(&app, local(TestRequest::get().uri("/v1/instances")).to_request()).await).await;
            assert_eq!(listed.instances.len(), 1);
            let one: Shown = read_body_json(call_service(&app, local(TestRequest::get().uri("/v1/instances/i1")).to_request()).await).await;
            assert_eq!(one, asking());
            // The stream of changes: its hello says the person may do
            // everything with the sessions, as a local program is the person.
            let opened = call_service(&app, local(TestRequest::get().uri("/v1/events")).to_request()).await;
            assert_eq!(opened.status(), 200);
            let mut body = std::pin::pin!(opened.into_body());
            let first = std::future::poll_fn(|context| actix_web::body::MessageBody::poll_next(body.as_mut(), context)).await.unwrap().unwrap();
            let text = String::from_utf8_lossy(&first).to_string();
            assert!(text.starts_with("retry: 2000\n\nevent: hello\n"), "{text}");
            assert!(text.contains(r#""sessions":[],"may":{"see_sessions":true,"type_into_sessions":true,"open_sessions":true}"#), "{text}");
            // What a device does to an instance stays a device's: a local
            // program calls a tool for it (`/v1/call`), as the window does.
            let say = local(TestRequest::post().uri("/v1/instances/i1/say").set_json(json!({ "words": "hi" })));
            assert_eq!(call_service(&app, say.to_request()).await.status(), 401);
            let unpair = local(TestRequest::post().uri("/v1/unpair").set_json(json!({})));
            assert_eq!(call_service(&app, unpair.to_request()).await.status(), 401);
        });
    }

    /// A hello as a device that paired before there were sessions reads
    /// it: the fields it knows are as they were, in their place.
    #[test]
    fn the_stream_of_changes_opens_as_it_did_with_the_sessions_after_what_was_there() {
        let (shared, _, _) = shared(false);
        rt::System::new().block_on(async {
            let app = init_service(App::new().app_data(shared).configure(table)).await;
            let opened = call_service(&app, TestRequest::get().uri("/v1/events").insert_header(bearer()).to_request()).await;
            let mut body = std::pin::pin!(opened.into_body());
            let first = std::future::poll_fn(|context| actix_web::body::MessageBody::poll_next(body.as_mut(), context)).await.unwrap().unwrap();
            let text = String::from_utf8_lossy(&first).to_string();
            assert!(text.starts_with(r#"retry: 2000

event: hello
data: {"protocol":1,"name":"Studio Mac","may_start":false,"instances":[{"#), "{text}");
            // No session is told of while the person has not switched seeing on.
            assert!(text.ends_with(r#"],"sessions":[],"may":{"see_sessions":false,"type_into_sessions":false,"open_sessions":false}}

"#), "{text}");
        });
    }

    #[test]
    fn a_server_given_no_local_token_calls_nobody_local() {
        let (shared, _, _) = shared(false);
        shared.listens_on(8443);
        rt::System::new().block_on(async {
            let app = init_service(App::new().app_data(shared).configure(table)).await;
            let quit = from_here(TestRequest::post().uri("/v1/quit").set_json(json!({}))).insert_header(local_token());
            assert_eq!(call_service(&app, quit.to_request()).await.status(), 401);
            let hello = from_here(TestRequest::get().uri("/v1/hello")).insert_header(local_token()).to_request();
            let said: serde_json::Value = read_body_json(call_service(&app, hello).await).await;
            assert_eq!(said.get("local"), None);
        });
    }

    #[test]
    fn a_used_code_is_gone() {
        let (shared, _, devices) = shared(false);
        let code = shared.door().open(now(), [0, 1, 2, 3, 4, 5]);
        rt::System::new().block_on(async {
            let app = init_service(App::new().app_data(shared).configure(table)).await;
            let ask = json!({ "code": code, "device": "curl" });
            let first = call_service(&app, TestRequest::post().uri("/v1/pair").set_json(&ask).to_request()).await;
            assert_eq!(first.status(), 200);
            let paired: Paired = read_body_json(first).await;
            assert_eq!(paired.device, "d2");
            assert_eq!(paired.token.len(), 64);
            assert_eq!(devices.find(&hash(&paired.token)).map(|device| device.name), Some("curl".to_string()));
            let again = call_service(&app, TestRequest::post().uri("/v1/pair").set_json(&ask).to_request()).await;
            assert_eq!(again.status(), 410);
            let problem: Problem = read_body_json(again).await;
            assert_eq!(problem.code, Code::CodeGone);
        });
    }

    #[test]
    fn the_fifth_wrong_code_makes_a_new_one_over_the_wire() {
        let (shared, _, _) = shared(false);
        let code = shared.door().open(now(), [0, 1, 2, 3, 4, 5]);
        let door = shared.clone();
        rt::System::new().block_on(async {
            let app = init_service(App::new().app_data(shared).configure(table)).await;
            let wrong = json!({ "code": "ZZZZZZ", "device": "curl" });
            for _ in 0..5 {
                let refused = call_service(&app, TestRequest::post().uri("/v1/pair").set_json(&wrong).to_request()).await;
                assert_eq!(refused.status(), 401);
            }
            let now_open = door.door().code(now()).map(str::to_string);
            assert!(now_open.is_some());
            assert_ne!(now_open, Some(code));
        });
    }

    /// An owner that counts how often it was told the code changed.
    struct Counting {
        told: std::sync::atomic::AtomicUsize,
    }

    impl crate::Owner for Counting {
        fn may_start(&self) -> bool {
            false
        }

        fn code_changed(&self) {
            self.told.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
    }

    /// The app is told each time the door changes by itself: at the fifth
    /// wrong code (a new one), and when the twentieth closes it; never for
    /// a wrong code that changes nothing.
    #[test]
    fn the_owner_is_told_when_wrong_codes_change_the_door() {
        let owner = Arc::new(Counting { told: std::sync::atomic::AtomicUsize::new(0) });
        let shared = Data::new(Shared::new("Studio Mac", Arc::new(Still::new(vec![asking()])), Arc::new(MemoryDevices::new()), owner.clone()));
        shared.door().open(now(), [0, 1, 2, 3, 4, 5]);
        let door = shared.clone();
        let told = || owner.told.load(std::sync::atomic::Ordering::SeqCst);
        let mut seen = Vec::new();
        rt::System::new().block_on(async {
            let app = init_service(App::new().app_data(shared).configure(table)).await;
            let wrong = json!({ "code": "ZZZZZZ", "device": "curl" });
            for _ in 0..20 {
                call_service(&app, TestRequest::post().uri("/v1/pair").set_json(&wrong).to_request()).await;
                seen.push(told());
            }
        });
        assert_eq!(seen[3], 0, "four wrong codes change nothing");
        assert_eq!(seen[4], 1, "the fifth makes a new code");
        assert_eq!(seen[19], 4, "every fifth: a new code three times, then the door closes");
        assert_eq!(door.door().code(now()), None);
    }

    #[test]
    fn a_request_without_a_valid_token_is_refused() {
        let (shared, _, _) = shared(false);
        rt::System::new().block_on(async {
            let app = init_service(App::new().app_data(shared).configure(table)).await;
            let none = call_service(&app, TestRequest::get().uri("/v1/instances").to_request()).await;
            assert_eq!(none.status(), 401);
            let wrong = TestRequest::get().uri("/v1/instances").insert_header(("authorization", "Bearer nope")).to_request();
            assert_eq!(call_service(&app, wrong).await.status(), 401);
        });
    }

    #[test]
    fn a_removed_device_gets_401_and_its_open_stream_gets_bye() {
        let (shared, _, devices) = shared(false);
        rt::System::new().block_on(async {
            let app = init_service(App::new().app_data(shared).configure(table)).await;
            let opened = call_service(&app, TestRequest::get().uri("/v1/events").insert_header(bearer()).to_request()).await;
            assert_eq!(opened.status(), 200);
            devices.forget("d1").unwrap();
            // The stream ends after `bye`, so the whole of it can be read.
            let Ok(body) = to_bytes(opened.into_body()).await else { panic!("the stream did not read") };
            let text = String::from_utf8_lossy(&body);
            assert!(text.starts_with("retry: 2000\n\nevent: hello\n"), "{text}");
            assert!(text.ends_with("event: bye\ndata: {\"error\":\"This device was removed on the server.\",\"code\":\"not_paired\"}\n\n"), "{text}");
            let after = call_service(&app, TestRequest::get().uri("/v1/instances").insert_header(bearer()).to_request()).await;
            assert_eq!(after.status(), 401);
        });
    }

    #[test]
    fn a_yes_to_another_call_is_stale_and_the_right_one_is_allowed() {
        let (shared, still, _) = shared(false);
        rt::System::new().block_on(async {
            let app = init_service(App::new().app_data(shared).configure(table)).await;
            let wrong = TestRequest::post().uri("/v1/instances/i1/allow").insert_header(bearer()).set_json(json!({ "call": "wrong", "yes": true }));
            let stale = call_service(&app, wrong.to_request()).await;
            assert_eq!(stale.status(), 409);
            assert_eq!(read_body_json::<Problem, _>(stale).await.code, Code::Stale);
            let right = TestRequest::post().uri("/v1/instances/i1/allow").insert_header(bearer()).set_json(json!({ "call": "call-1", "yes": true }));
            let allowed: Done = read_body_json(call_service(&app, right.to_request()).await).await;
            assert_eq!(allowed.done, "Allowed.");
        });
        assert_eq!(still.acted().len(), 2);
    }

    #[test]
    fn again_and_shorten_are_routes_that_reach_the_instances() {
        let (shared, still, _) = shared(false);
        rt::System::new().block_on(async {
            let app = init_service(App::new().app_data(shared).configure(table)).await;
            let again = TestRequest::post().uri("/v1/instances/i1/again").insert_header(bearer()).set_json(json!({}));
            let done: Done = read_body_json(call_service(&app, again.to_request()).await).await;
            assert_eq!(done.done, "Tried again.");
            let shorten = TestRequest::post().uri("/v1/instances/i1/shorten").insert_header(bearer()).set_json(json!({}));
            let done: Done = read_body_json(call_service(&app, shorten.to_request()).await).await;
            assert_eq!(done.done, "Shortened.");
            let unpaired = TestRequest::post().uri("/v1/instances/i1/again").set_json(json!({}));
            assert_eq!(call_service(&app, unpaired.to_request()).await.status(), 401);
        });
        assert_eq!(still.acted(), [Action::Again { id: "i1".into() }, Action::Shorten { id: "i1".into() }]);
    }

    #[test]
    fn starting_while_the_switch_is_off_is_start_off() {
        let (shared, still, _) = shared(false);
        rt::System::new().block_on(async {
            let app = init_service(App::new().app_data(shared).configure(table)).await;
            let start = TestRequest::post().uri("/v1/instances").insert_header(bearer()).set_json(json!({ "engine": "helper" }));
            let off = call_service(&app, start.to_request()).await;
            assert_eq!(off.status(), 403);
            assert_eq!(read_body_json::<Problem, _>(off).await.code, Code::StartOff);
        });
        assert!(still.acted().is_empty());
    }

    #[test]
    fn a_page_of_another_site_is_origin_refused() {
        let (shared, _, _) = shared(false);
        rt::System::new().block_on(async {
            let app = init_service(App::new().app_data(shared).configure(table)).await;
            let request = TestRequest::get()
                .uri("/v1/instances")
                .insert_header(bearer())
                .insert_header(("origin", "https://evil.example"))
                .insert_header(("host", "127.0.0.1:8443"))
                .to_request();
            let refused = call_service(&app, request).await;
            assert_eq!(refused.status(), 403);
            assert_eq!(read_body_json::<Problem, _>(refused).await.code, Code::OriginRefused);
        });
    }

    #[test]
    fn a_body_over_64_kb_is_too_large() {
        let (shared, still, _) = shared(false);
        rt::System::new().block_on(async {
            let app = init_service(App::new().app_data(shared).configure(table)).await;
            let words = "x".repeat(MOST_BODY);
            let say = TestRequest::post().uri("/v1/instances/i1/say").insert_header(bearer()).set_json(json!({ "words": words }));
            let large = call_service(&app, say.to_request()).await;
            assert_eq!(large.status(), 413);
            assert_eq!(read_body_json::<Problem, _>(large).await.code, Code::TooLarge);
        });
        assert!(still.acted().is_empty());
    }

    #[test]
    fn a_body_that_never_arrives_is_too_slow() {
        rt::System::new().block_on(async {
            // (`pending`: a body whose next piece never comes.)
            let never = futures_util::stream::pending::<Result<Bytes, String>>();
            let refused = read_within(never, Duration::from_millis(50), MOST_BODY).await.unwrap_err();
            assert_eq!(refused.code, Code::TooSlow);
            assert_eq!(refused.code.status(), 408);
        });
    }

    #[test]
    fn a_text_plain_post_from_another_origin_is_refused() {
        let (shared, _, devices) = shared(false);
        shared.door().open(now(), [0, 1, 2, 3, 4, 5]);
        rt::System::new().block_on(async {
            let app = init_service(App::new().app_data(shared).configure(table)).await;
            let request = TestRequest::post()
                .uri("/v1/pair")
                .insert_header(("origin", "https://evil.example"))
                .insert_header(("content-type", "text/plain"))
                .set_payload(r#"{"code":"ABCDEF","device":"page"}"#)
                .to_request();
            assert_eq!(call_service(&app, request).await.status(), 400);
        });
        assert_eq!(devices.list().len(), 1);
    }

    #[test]
    fn a_preflight_gets_no_cors_headers() {
        let (shared, _, _) = shared(false);
        rt::System::new().block_on(async {
            let app = init_service(App::new().app_data(shared).configure(table)).await;
            let request = TestRequest::default()
                .method(actix_web::http::Method::OPTIONS)
                .uri("/v1/pair")
                .insert_header(("origin", "https://evil.example"))
                .insert_header(("access-control-request-method", "POST"))
                .to_request();
            let answered = call_service(&app, request).await;
            assert_eq!(answered.status(), 404);
            assert!(answered.headers().get("access-control-allow-origin").is_none());
        });
    }

    #[test]
    fn a_body_that_is_not_json_or_a_bad_id_is_a_bad_request() {
        let (shared, _, _) = shared(false);
        rt::System::new().block_on(async {
            let app = init_service(App::new().app_data(shared).configure(table)).await;
            let text = TestRequest::post().uri("/v1/instances/i1/say").insert_header(bearer()).set_payload("hi").to_request();
            assert_eq!(call_service(&app, text).await.status(), 400);
            let bad_id = TestRequest::get().uri("/v1/instances/I..1").insert_header(bearer()).to_request();
            assert_eq!(call_service(&app, bad_id).await.status(), 400);
            let missing = TestRequest::get().uri("/v1/instances/nope").insert_header(bearer()).to_request();
            assert_eq!(call_service(&app, missing).await.status(), 404);
        });
    }
}
