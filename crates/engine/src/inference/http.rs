//! inference/http.rs: one request on a computer, with ureq on a thread of its own.
//!
//! A redirect is never followed, so a key goes to the address the person named and to no other; and
//! what is for this computer goes to it directly, never through a proxy.

use std::io::Read as _;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Poll, Waker};
use std::time::Duration;

use super::address::is_here;
use super::line::Turn;
use super::trouble::Trouble;
use super::{Exchange, Reply};

/// How long an answer may take, and how long a server's list of models.
const MOST_FOR_AN_ANSWER: Duration = Duration::from_secs(600);
const MOST_FOR_A_LIST: Duration = Duration::from_secs(15);
/// And how long it may take to count a prompt: every request waits for that, and without it the length is estimated.
const MOST_FOR_A_COUNT: Duration = Duration::from_secs(5);
/// How long it may take until a server is reached at all. The system itself waits for minutes for a computer that is
/// off (136 s from Linux, 2026-12-25). A model that thinks has been reached: this is no limit for it. Over https the two
/// also agree on their keys in that time, for which a server that is busy may take longer.
const MOST_TO_CONNECT: Duration = Duration::from_secs(5);
const MOST_TO_CONNECT_SAFELY: Duration = Duration::from_secs(15);

fn most_for(asked: &Exchange) -> Duration {
    match &asked.body {
        None => MOST_FOR_A_LIST,
        Some(_) if asked.path == super::local::COUNTS => MOST_FOR_A_COUNT,
        Some(_) => MOST_FOR_AN_ANSWER,
    }
}

pub async fn exchange(asked: Exchange) -> Result<Reply, Trouble> {
    let address = asked.address.clone();
    let broke = Trouble::NothingAnswers { address, why: "asking it broke off".into() };
    let mut asked = asked;
    let waits = Waits { is_let_go: Arc::default(), turn: Arc::new(Mutex::new(asked.turn.take())) };
    let (is_let_go, turn) = (waits.is_let_go.clone(), waits.turn.clone());
    on_a_thread(move || {
        let sent = sent(&mut asked, &is_let_go);
        turn.lock().unwrap_or_else(PoisonError::into_inner).take();
        sent
    })
    .await
    .unwrap_or(Err(broke))
}

/// How long a server is given to be done with a request that nobody waits for any more, before another is sent to it.
const TO_LET_GO: Duration = Duration::from_secs(10);

/// Whoever waits for the answer, and the place at the server.
struct Waits {
    is_let_go: Arc<AtomicBool>,
    turn: Arc<Mutex<Option<Turn>>>,
}

impl Drop for Waits {
    fn drop(&mut self) {
        self.is_let_go.store(true, Ordering::Relaxed);
        let turn = self.turn.clone();
        if turn.lock().unwrap_or_else(PoisonError::into_inner).is_some() {
            std::thread::spawn(move || {
                std::thread::sleep(TO_LET_GO);
                turn.lock().unwrap_or_else(PoisonError::into_inner).take();
            });
        }
    }
}

fn sent(asked: &mut Exchange, is_let_go: &AtomicBool) -> Result<Reply, Trouble> {
    let mut comes = asked.comes.take();
    let asked = &*asked;
    let failed = |problem: ureq::Error| Trouble::NothingAnswers { address: asked.address.clone(), why: asked.key.hidden_in(&problem.to_string()) };
    let agent = agent(asked);
    let url = format!("{}{}", asked.address, asked.path);
    let answered = match &asked.body {
        Some(body) => {
            let mut going = agent.post(&url).content_type("application/json");
            for (name, value) in &asked.headers {
                going = going.header(*name, value);
            }
            going.send(body.to_string())
        }
        None => {
            let mut going = agent.get(&url);
            for (name, value) in &asked.headers {
                going = going.header(*name, value);
            }
            going.call()
        }
    };
    let mut answer = answered.map_err(failed)?;
    let status = answer.status().as_u16();
    let Some(comes) = comes.as_mut() else {
        let body = answer.body_mut().read_to_string().map_err(failed)?;
        return Ok(Reply { status, body });
    };
    let (mut body, mut bytes, mut from) = (Vec::new(), [0; 8192], answer.body_mut().as_reader());
    // (Let go of, the connection is closed, and with it the server's work ends.)
    while !is_let_go.load(Ordering::Relaxed) {
        match from.read(&mut bytes).map_err(|problem| failed(problem.into()))? {
            0 => break,
            read => {
                comes(&bytes[..read]);
                body.extend_from_slice(&bytes[..read]);
            }
        }
    }
    Ok(Reply { status, body: String::from_utf8_lossy(&body).into_owned() })
}

/// ureq is built with no crypto library of its own, and is given ring, as `crates/agent` does.
// (`allow(deprecated)`: rustls marks ring's set as old because it lacks the post-quantum exchange.)
#[allow(deprecated)]
fn agent(asked: &Exchange) -> ureq::Agent {
    let ring = Arc::new(rustls::crypto::ring::default_provider());
    let tls = ureq::tls::TlsConfig::builder().unversioned_rustls_crypto_provider(ring).build();
    let to_connect = if asked.address.starts_with("https://") { MOST_TO_CONNECT_SAFELY } else { MOST_TO_CONNECT };
    let config = ureq::Agent::config_builder().http_status_as_error(false).max_redirects(0).timeout_global(Some(most_for(asked))).timeout_connect(Some(to_connect)).tls_config(tls);
    let config = if is_here(&asked.address) { config.proxy(None) } else { config };
    config.build().into()
}

/// What `work` gives, without the caller's thread standing still for it; none if it panicked.
pub(super) async fn on_a_thread<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let waiting: Arc<Mutex<Option<Waker>>> = Arc::default();
    let waiter = waiting.clone();
    let (give, given) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).ok();
        // Nobody takes it any more when the request was stopped.
        let _ = give.send(done);
        if let Some(waker) = waiter.lock().unwrap().take() {
            waker.wake();
        }
    });
    std::future::poll_fn(move |cx| {
        // First the waker, then the look: an answer that comes in between still wakes it.
        *waiting.lock().unwrap() = Some(cx.waker().clone());
        given.try_recv().map_or(Poll::Pending, Poll::Ready)
    })
    .await
}
