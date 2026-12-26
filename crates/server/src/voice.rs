//! The routes by which a paired device has this machine listen and speak for it (`dry_core::remote`, `voice.rs`, has
//! the messages). The server knows no model: it asks the app (`Voices`).
//!
//! ```text
//!   GET  /v1/voice        any paired device ─► Voices::lent
//!   POST /v1/voice/ready  the remote control ─► Voices::ready (both are read into memory)
//!   POST /v1/voice/hear   the remote control ─► Voices::hear: sound in, the words that came since out
//!   POST /v1/voice/say    the remote control ─► Voices::say ─► sound, while it is made
//!                            the device goes away, or wants silence ─► nothing more of it is made
//! ```

use crate::devices::Device;
use crate::grants::Wants;
use crate::guard::{self, Caller};
use crate::routes::{answer, problem_response, read_json};
use crate::shared::Shared;
use actix_web::http::header::CACHE_CONTROL;
use actix_web::rt::time::sleep;
use actix_web::web::{self, Bytes, Data, Payload};
use actix_web::{HttpRequest, HttpResponse};
use dry_core::remote::{Code, Done, HearAsk, HeardThere, Lent, Problem, SayAsk};
use futures_util::StreamExt as _;
use futures_util::stream::{once, unfold};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Duration;

/// How often a stream looks for the next piece of the sound.
const LOOK_EVERY: Duration = Duration::from_millis(10);

/// A piece of the sound as it travels, or why there is no more.
pub type Piece = Result<Vec<u8>, Problem>;

/// What the app answers for the machine it runs on.
pub trait Voices: Send + Sync {
    /// Who listens and who speaks here; the server adds whose machine it is, and what the device may.
    fn lent(&self) -> Result<Lent, Problem>;
    /// Read both into memory, beside whatever goes on: they are asked soon.
    fn ready(&self) -> Result<(), Problem>;
    /// `device` is who asks: one at a time is listened to.
    fn hear(&self, device: &str, ask: HearAsk) -> Result<HeardThere, Problem>;
    /// The pieces of the sound, until the channel closes. `gone` is set when nobody waits any more.
    fn say(&self, ask: SayAsk, gone: Arc<AtomicBool>) -> Result<Receiver<Piece>, Problem>;
}

/// A server whose app lends no ears and no voice.
pub struct NoVoices;

impl Voices for NoVoices {
    fn lent(&self) -> Result<Lent, Problem> {
        Ok(Lent::default())
    }

    fn ready(&self) -> Result<(), Problem> {
        Ok(())
    }

    fn hear(&self, _device: &str, _ask: HearAsk) -> Result<HeardThere, Problem> {
        Err(Problem::new(Code::NotFound, "Nobody listens here."))
    }

    fn say(&self, _ask: SayAsk, _gone: Arc<AtomicBool>) -> Result<Receiver<Piece>, Problem> {
        Err(Problem::new(Code::NotFound, "Nobody speaks here."))
    }
}

pub fn table(config: &mut web::ServiceConfig) {
    config
        .route("/v1/voice", web::get().to(get_lent))
        .route("/v1/voice/ready", web::post().to(post_ready))
        .route("/v1/voice/hear", web::post().to(post_hear))
        .route("/v1/voice/say", web::post().to(post_say));
}

async fn get_lent(request: HttpRequest, shared: Data<Shared>) -> HttpResponse {
    let may_use = match guard::caller(&request, &shared) {
        Ok(Caller::Device(device)) => shared.asks(&device, Wants::WorkAsYou).is_ok(),
        Ok(Caller::Local) => true,
        Err(problem) => return problem_response(problem),
    };
    let computer = shared.name.clone();
    answer(waited(&shared, |voices| voices.lent()).await.map(|lent| Lent { computer, may_use, ..lent }))
}

async fn post_ready(request: HttpRequest, shared: Data<Shared>) -> HttpResponse {
    if let Err(problem) = may_use(&request, &shared) {
        return problem_response(problem);
    }
    answer(waited(&shared, |voices| voices.ready()).await.map(|()| Done { done: "they get ready".into() }))
}

async fn post_hear(request: HttpRequest, shared: Data<Shared>, body: Payload) -> HttpResponse {
    let device = match may_use(&request, &shared) {
        Ok(device) => device,
        Err(problem) => return problem_response(problem),
    };
    match read_json::<HearAsk>(&request, body).await {
        Ok(ask) => answer(waited(&shared, move |voices| voices.hear(&device.id, ask)).await),
        Err(problem) => problem_response(problem),
    }
}

async fn post_say(request: HttpRequest, shared: Data<Shared>, body: Payload) -> HttpResponse {
    if let Err(problem) = may_use(&request, &shared) {
        return problem_response(problem);
    }
    let ask = match read_json::<SayAsk>(&request, body).await {
        Ok(ask) => ask,
        Err(problem) => return problem_response(problem),
    };
    let waits = Waits(Arc::default());
    let gone = Arc::clone(&waits.0);
    let pieces = match waited(&shared, move |voices| voices.say(ask, gone)).await {
        Ok(pieces) => pieces,
        Err(problem) => return problem_response(problem),
    };
    // (Why it cannot be said is known by its first piece: until then the answer can still be a problem.)
    let first = match next(&pieces).await {
        Some(Err(problem)) => return problem_response(problem),
        Some(Ok(first)) => first,
        None => return problem_response(Problem::new(Code::Internal, "No sound came of it.")),
    };
    let rest = unfold((pieces, waits), |(pieces, waits)| async move {
        // (Broken off, the device knows that it was not all.)
        let piece = next(&pieces).await?.map(Bytes::from).map_err(|problem| actix_web::error::ErrorInternalServerError(problem.error));
        Some((piece, (pieces, waits)))
    });
    let sound = once(async move { Ok::<_, actix_web::Error>(Bytes::from(first)) }).chain(rest);
    HttpResponse::Ok().content_type("application/octet-stream").insert_header((CACHE_CONTROL, "no-store")).streaming(Box::pin(sound))
}

/// Ask the app on a thread where waiting holds up no other request.
async fn waited<T: Send + 'static>(shared: &Data<Shared>, ask: impl FnOnce(&dyn Voices) -> Result<T, Problem> + Send + 'static) -> Result<T, Problem> {
    let voices = Arc::clone(&shared.voices);
    web::block(move || ask(voices.as_ref())).await.unwrap_or_else(|why| Err(Problem::new(Code::Internal, why.to_string())))
}

/// Only a device with all the person's rights here: a model that listens or speaks is a program of theirs.
fn may_use(request: &HttpRequest, shared: &Shared) -> Result<Device, Problem> {
    let device = guard::device(request, shared.devices.as_ref())?;
    shared.asks(&device, Wants::WorkAsYou)?;
    Ok(device)
}

/// The device waits for as long as this is held: the stream drops it when the connection is gone.
struct Waits(Arc<AtomicBool>);

impl Drop for Waits {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

async fn next(pieces: &Receiver<Piece>) -> Option<Piece> {
    loop {
        match pieces.try_recv() {
            Ok(piece) => return Some(piece),
            Err(TryRecvError::Disconnected) => return None,
            Err(TryRecvError::Empty) => sleep(LOOK_EVERY).await,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::{Devices as _, MemoryDevices};
    use crate::pairing;
    use crate::shared::Fixed;
    use actix_web::body::to_bytes;
    use actix_web::test::{TestRequest, call_service, init_service};
    use dry_core::instances::fixture::Still;
    use dry_core::remote::{Came, Grant, LentModel};
    use std::sync::Mutex;
    use std::sync::mpsc::channel;

    /// Hears who spoke and how much, and says the words' own bytes.
    #[derive(Default)]
    struct Parrot(Mutex<Option<Arc<AtomicBool>>>);

    impl Voices for Parrot {
        fn lent(&self) -> Result<Lent, Problem> {
            Ok(Lent { hears: Some(LentModel { name: "Parrot".into(), ..LentModel::default() }), ..Lent::default() })
        }

        fn ready(&self) -> Result<(), Problem> {
            Ok(())
        }

        fn hear(&self, device: &str, ask: HearAsk) -> Result<HeardThere, Problem> {
            Ok(HeardThere { came: vec![Came::Words { words: format!("{device} {}", ask.sound), is_final: ask.end }] })
        }

        fn say(&self, ask: SayAsk, gone: Arc<AtomicBool>) -> Result<Receiver<Piece>, Problem> {
            let (tell, told) = channel();
            for piece in ask.words.split(' ') {
                let piece = if piece == "no" { Err(Problem::new(Code::NotNow, "It is hoarse.")) } else { Ok(piece.into()) };
                tell.send(piece).unwrap();
            }
            *self.0.lock().unwrap() = Some(gone);
            Ok(told)
        }
    }

    #[test]
    fn any_paired_device_sees_who_speaks_and_only_the_remote_control_is_heard() {
        actix_web::rt::System::new().block_on(seen_by_all_and_used_by_one());
    }

    async fn seen_by_all_and_used_by_one() {
        let devices = Arc::new(MemoryDevices::new());
        for (id, grant) in [("d2", Some(Grant::Watch)), ("d3", Some(Grant::Control))] {
            devices.add(Device { id: id.into(), name: id.into(), hash: pairing::hash(id), paired: 1, seen: 1, remote: true, grant }).unwrap();
        }
        let parrot = Arc::new(Parrot::default());
        let shared = Shared::new("Studio Mac", Arc::new(Still::new(vec![])), devices, Arc::new(Fixed { may_start: true })).with_voices(parrot.clone());
        let app = init_service(actix_web::App::new().app_data(Data::new(shared)).configure(table)).await;
        let bearer = |id: &str| ("authorization", format!("Bearer {id}"));
        let hear = HearAsk { listening: "1".into(), sound: "AAAA".into(), ..HearAsk::default() };
        let say = |words: &str| SayAsk { words: words.into(), language: "en-US".into(), speed: 1. };

        assert_eq!(call_service(&app, TestRequest::get().uri("/v1/voice").to_request()).await.status(), 401);
        assert_eq!(call_service(&app, TestRequest::post().uri("/v1/voice/hear").set_json(&hear).to_request()).await.status(), 401);
        for (id, may) in [("d2", false), ("d3", true)] {
            let lent = call_service(&app, TestRequest::get().uri("/v1/voice").insert_header(bearer(id)).to_request()).await;
            let lent: Lent = serde_json::from_slice(&to_bytes(lent.into_body()).await.unwrap()).unwrap();
            assert_eq!((lent.computer.as_str(), lent.may_use, lent.hears.is_some(), lent.speaks), ("Studio Mac", may, true, None), "{id}");
            let status = if may { 200 } else { 403 };
            assert_eq!(call_service(&app, TestRequest::post().uri("/v1/voice/ready").insert_header(bearer(id)).to_request()).await.status(), status, "{id}");
            let heard = call_service(&app, TestRequest::post().uri("/v1/voice/hear").insert_header(bearer(id)).set_json(&hear).to_request()).await;
            assert_eq!(heard.status(), status, "{id}");
            let said = call_service(&app, TestRequest::post().uri("/v1/voice/say").insert_header(bearer(id)).set_json(say("a b c")).to_request()).await;
            assert_eq!(said.status(), status, "{id}");
            if may {
                let heard: HeardThere = serde_json::from_slice(&to_bytes(heard.into_body()).await.unwrap()).unwrap();
                assert_eq!(heard.came, [Came::Words { words: "d3 AAAA".into(), is_final: false }], "whoever listens knows whom it hears");
                assert_eq!(to_bytes(said.into_body()).await.unwrap(), "abc");
            }
        }
        assert!(parrot.0.lock().unwrap().as_ref().unwrap().load(Ordering::Relaxed), "whoever speaks hears that nobody waits");
        let said = |words: &str| TestRequest::post().uri("/v1/voice/say").insert_header(bearer("d3")).set_json(say(words)).to_request();
        assert!(!call_service(&app, said("no")).await.status().is_success(), "what cannot be said at all is a problem");
        let broken = call_service(&app, said("a no")).await;
        assert!(to_bytes(broken.into_body()).await.is_err(), "and what stops in the middle is broken off");
    }
}
