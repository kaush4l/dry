//! The routes by which a page this server gave out keeps its agents and chats here, and nowhere else. The server
//! knows neither: it asks the app (`Chats`), and passes JSON on (`engine::store::told` has the messages).
//!
//! ```text
//!   GET  /v1/chats?from=PAGE&since=VERSION   the remote control ─► what is other than in VERSION, once
//!                                                                  anything is (after `HOLD`: the version alone)
//!   POST /v1/chats                           the remote control ─► its changes, kept
//! ```

use std::sync::Arc;
use std::time::{Duration, Instant};

use actix_web::rt::time::sleep;
use actix_web::web::{self, Data, Payload, Query};
use actix_web::{HttpRequest, HttpResponse};
use dry_core::remote::{Code, Problem};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::grants::Wants;
use crate::guard;
use crate::routes::{answer, problem_response, read_json_within};
use crate::shared::Shared;

/// The largest body taken: one agent that a browser kept for itself, with its whole chat.
const MOST_SENT: usize = 24 * 1024 * 1024;

/// How long one may take to arrive: such a chat over a slow connection.
const MOST_SENDING: Duration = Duration::from_secs(120);

/// How long a page that has everything is kept waiting for news.
const HOLD: Duration = Duration::from_secs(25);

/// How often it is looked whether there is any.
const LOOK_EVERY: Duration = Duration::from_millis(700);

/// The app's agents and chats, for its pages.
pub trait Chats: Send + Sync {
    /// What is other than in the version `since`, or nothing while that is how it is.
    fn told(&self, from: &str, since: &str) -> Result<Option<Value>, Problem>;
    fn keep(&self, sent: Value) -> Result<Value, Problem>;
}

/// A server whose app keeps none.
pub struct NoChats;

impl Chats for NoChats {
    fn told(&self, _from: &str, _since: &str) -> Result<Option<Value>, Problem> {
        Err(Problem::new(Code::NotFound, "No chats are kept here."))
    }

    fn keep(&self, _sent: Value) -> Result<Value, Problem> {
        Err(Problem::new(Code::NotFound, "No chats are kept here."))
    }
}

pub fn table(config: &mut web::ServiceConfig) {
    config.route("/v1/chats", web::get().to(get_chats)).route("/v1/chats", web::post().to(post_chats));
}

#[derive(Deserialize)]
struct Asked {
    from: String,
    #[serde(default)]
    since: String,
}

/// Only a device with all the person's rights here: an agent it writes works on this machine as they do.
fn may_use(request: &HttpRequest, shared: &Shared) -> Result<(), Problem> {
    let device = guard::device(request, shared.devices.as_ref())?;
    shared.asks(&device, Wants::WorkAsYou)
}

async fn get_chats(request: HttpRequest, shared: Data<Shared>, asked: Query<Asked>) -> HttpResponse {
    let began = Instant::now();
    loop {
        // (Asked at every look: a device forgotten meanwhile hears nothing more.)
        if let Err(problem) = may_use(&request, &shared) {
            return problem_response(problem);
        }
        let (chats, from, since) = (Arc::clone(&shared.chats), asked.from.clone(), asked.since.clone());
        // (`block`: files are read, on a thread where waiting holds up no other request.)
        match web::block(move || chats.told(&from, &since)).await {
            Ok(Ok(Some(told))) => return answer(Ok(told)),
            Ok(Ok(None)) if began.elapsed() >= HOLD => return answer(Ok(json!({ "version": asked.since }))),
            Ok(Ok(None)) => sleep(LOOK_EVERY).await,
            Ok(Err(problem)) => return problem_response(problem),
            Err(why) => return problem_response(Problem::new(Code::Internal, why.to_string())),
        }
    }
}

async fn post_chats(request: HttpRequest, shared: Data<Shared>, body: Payload) -> HttpResponse {
    // (Before a large body is read.)
    if let Err(problem) = may_use(&request, &shared) {
        return problem_response(problem);
    }
    let sent = match read_json_within::<Value>(&request, body, MOST_SENT, MOST_SENDING).await {
        Ok(sent) => sent,
        Err(problem) => return problem_response(problem),
    };
    let chats = Arc::clone(&shared.chats);
    match web::block(move || chats.keep(sent)).await {
        Ok(kept) => answer(kept),
        Err(why) => problem_response(Problem::new(Code::Internal, why.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::{Device, Devices as _, MemoryDevices};
    use crate::pairing;
    use crate::shared::Fixed;
    use actix_web::test::{TestRequest, call_service, init_service, read_body_json};
    use dry_core::instances::fixture::Still;
    use dry_core::remote::Grant;
    use std::sync::Mutex;

    /// Its version is how many changes it was sent.
    #[derive(Default)]
    struct Counts(Mutex<Vec<Value>>);

    impl Chats for Counts {
        fn told(&self, _from: &str, since: &str) -> Result<Option<Value>, Problem> {
            let version = self.0.lock().unwrap().len().to_string();
            Ok((version != since).then(|| json!({ "version": version })))
        }

        fn keep(&self, sent: Value) -> Result<Value, Problem> {
            self.0.lock().unwrap().push(sent);
            Ok(json!({}))
        }
    }

    #[test]
    fn only_the_remote_control_reads_and_writes_and_one_that_waits_hears_of_a_change() {
        actix_web::rt::System::new().block_on(async {
            let devices = Arc::new(MemoryDevices::new());
            for (id, grant) in [("d1", None), ("d2", Some(Grant::Watch)), ("d3", Some(Grant::Control))] {
                devices.add(Device { id: id.into(), name: id.into(), hash: pairing::hash(id), paired: 1, seen: 1, remote: grant.is_some(), grant }).unwrap();
            }
            let chats = Arc::new(Counts::default());
            let shared = Shared::new("Studio Mac", Arc::new(Still::new(vec![])), devices, Arc::new(Fixed { may_start: true })).with_chats(chats.clone());
            let app = init_service(actix_web::App::new().app_data(Data::new(shared)).configure(table)).await;
            let bearer = |id: &str| ("authorization", format!("Bearer {id}"));
            assert_eq!(call_service(&app, TestRequest::get().uri("/v1/chats?from=p").to_request()).await.status(), 401);
            for (id, status) in [("d1", 403), ("d2", 403), ("d3", 200)] {
                assert_eq!(call_service(&app, TestRequest::get().uri("/v1/chats?from=p").insert_header(bearer(id)).to_request()).await.status(), status, "{id}");
                assert_eq!(call_service(&app, TestRequest::post().uri("/v1/chats").insert_header(bearer(id)).set_json(json!({})).to_request()).await.status(), status, "{id}");
            }
            // It has version 1, and waits; another writes.
            let waits = call_service(&app, TestRequest::get().uri("/v1/chats?from=p&since=1").insert_header(bearer("d3")).to_request());
            let writes = async {
                sleep(Duration::from_millis(50)).await;
                chats.keep(json!({})).unwrap();
            };
            let (heard, ()) = futures_util::future::join(waits, writes).await;
            assert_eq!(read_body_json::<Value, _>(heard).await, json!({ "version": "2" }));
        });
    }
}
