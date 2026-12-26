//! microphone.rs: the microphone as sound alone, for a model that hears; and the loudspeaker, for one that speaks.
//! Both are the browser's audio engine: a page may start it only once the person has pressed or typed something.
//!
//! ```text
//!   getUserMedia ─► microphone.js, beside the page ─► samples ─► Microphone::sound
//!   Loudspeaker::add ─► a piece, set to begin when the one before it ends
//! ```

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use dry_core::voice::{Can, Loudspeaker, Microphone, Sound, Why};
use wasm_bindgen::JsCast as _;
use wasm_bindgen::prelude::{Closure, JsValue};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::js_sys::{Float32Array, Object, Reflect};
use web_sys::{AudioBufferSourceNode, AudioContext, AudioContextState, AudioWorkletNode, MediaStream, MediaStreamConstraints, MessageEvent};

use super::listener::{close, is_allowed, name_of, was_allowed};

/// Beside index.html, copied there by Trunk.
const BESIDE_THE_PAGE: &str = "./microphone.js";

/// How long before a sound is to begin it is set, in seconds: less may be cut at its start.
const AHEAD: f64 = 0.03;

// ── The microphone ───────────────────────────────────────────────────────

/// Open for as long as it is held.
#[derive(Default)]
pub struct PageMicrophone(Option<Rc<RefCell<Heard>>>);

#[derive(Default)]
struct Heard {
    samples: Vec<f32>,
    rate: usize,
    problem: Option<Why>,
    open: Option<Open>,
}

struct Open {
    stream: MediaStream,
    context: AudioContext,
    node: AudioWorkletNode,
    _hears: Closure<dyn FnMut(MessageEvent)>,
}

impl Drop for Open {
    fn drop(&mut self) {
        close(&self.stream);
        if let Ok(port) = self.node.port() {
            port.set_onmessage(None);
        }
        // (It is closed in its own time.)
        let _ = self.context.close();
        sounds_as("playback");
    }
}

/// Whether this page may have a microphone at all, and was given it.
pub fn can() -> Can {
    match web_sys::window() {
        None => Can::NotHere(Why::NotInThisBrowser),
        Some(window) if !window.is_secure_context() => Can::NotHere(Why::NotTrusted),
        Some(_) if was_allowed() => Can::Ready,
        Some(_) => Can::WillAsk,
    }
}

impl Microphone for PageMicrophone {
    fn can(&self) -> Can {
        can()
    }

    fn open(&mut self) -> Result<(), Why> {
        sounds_as("play-and-record");
        // (Made while the person's press still counts: later it might not start.)
        let context = AudioContext::new().map_err(|problem| Why::Failed(name_of(&problem)))?;
        let heard = Rc::new(RefCell::new(Heard { rate: context.sample_rate() as usize, ..Heard::default() }));
        spawn_local(opens(context, Rc::downgrade(&heard)));
        self.0 = Some(heard);
        Ok(())
    }

    fn sound(&mut self) -> Result<Sound, Why> {
        let Some(heard) = &self.0 else { return Ok(Sound::default()) };
        let mut heard = heard.borrow_mut();
        match heard.problem.take() {
            Some(why) => Err(why),
            None => Ok(Sound { samples: std::mem::take(&mut heard.samples), rate: heard.rate }),
        }
    }

    fn close(&mut self) {
        self.0 = None;
    }
}

async fn opens(context: AudioContext, heard: Weak<RefCell<Heard>>) {
    match opened(&context, &heard).await {
        Ok(open) => {
            is_allowed();
            // (Let go of meanwhile, it is closed again right here.)
            if let Some(heard) = heard.upgrade() {
                heard.borrow_mut().open = Some(open);
            }
        }
        Err(problem) => {
            let _ = context.close();
            if let Some(heard) = heard.upgrade() {
                heard.borrow_mut().problem = Some(match name_of(&problem).as_str() {
                    "NotAllowedError" => Why::MicrophoneOff,
                    "NotFoundError" | "NotReadableError" => Why::NoMicrophone,
                    name => Why::Failed(name.to_string()),
                });
            }
        }
    }
}

async fn opened(context: &AudioContext, heard: &Weak<RefCell<Heard>>) -> Result<Open, JsValue> {
    // (Without the first, it hears its own loudspeaker.)
    let kind = Object::new();
    for wish in ["echoCancellation", "noiseSuppression", "autoGainControl"] {
        Reflect::set(&kind, &wish.into(), &JsValue::TRUE)?;
    }
    let wanted = MediaStreamConstraints::new();
    wanted.set_audio(&kind);
    let devices = web_sys::window().ok_or("there is no page")?.navigator().media_devices()?;
    let stream: MediaStream = JsFuture::from(devices.get_user_media_with_constraints(&wanted)?).await?.unchecked_into();
    let node = async {
        JsFuture::from(context.audio_worklet()?.add_module(BESIDE_THE_PAGE)?).await?;
        AudioWorkletNode::new(context, "dry-microphone")
    };
    let node = node.await.inspect_err(|_| close(&stream))?;
    let to = heard.clone();
    let hears = Closure::<dyn FnMut(MessageEvent)>::new(move |event: MessageEvent| {
        if let (Some(heard), Ok(piece)) = (to.upgrade(), event.data().dyn_into::<Float32Array>()) {
            heard.borrow_mut().samples.extend(piece.to_vec());
        }
    });
    let open = Open { stream, context: context.clone(), node, _hears: hears };
    open.node.port()?.set_onmessage(Some(open._hears.as_ref().unchecked_ref()));
    context.create_media_stream_source(&open.stream)?.connect_with_audio_node(&open.node)?;
    // (It gives no sound; but what leads nowhere is not run by every browser.)
    open.node.connect_with_audio_node(&context.destination())?;
    if context.state() == AudioContextState::Suspended {
        JsFuture::from(context.resume()?).await?;
    }
    Ok(open)
}

/// Tell a phone what the sound is for: it then takes the right loudspeaker, and plays with the ringer off too.
/// (`navigator.audioSession`: Safari alone has it.)
fn sounds_as(kind: &str) {
    let session = web_sys::window().and_then(|window| Reflect::get(&window.navigator(), &"audioSession".into()).ok());
    if let Some(session) = session.filter(JsValue::is_object) {
        let _ = Reflect::set(&session, &"type".into(), &kind.into());
    }
}

// ── The loudspeaker ──────────────────────────────────────────────────────

thread_local! {
    /// One for the page: a browser allows few, and one the person's press has started stays so.
    static PLAYS: RefCell<Option<AudioContext>> = const { RefCell::new(None) };
}

/// The page's audio engine, awake if the browser lets it be.
fn plays() -> Option<AudioContext> {
    let context = PLAYS.with_borrow_mut(|plays| {
        if plays.is_none() {
            *plays = AudioContext::new().ok();
        }
        plays.clone()
    })?;
    if context.state() != AudioContextState::Running {
        let _ = context.resume();
    }
    Some(context)
}

/// Wake the loudspeaker at each press until it is awake: a reply comes long after one, and a page that was
/// never pressed may make no sound.
pub fn wakes_at_a_press() {
    let Some(window) = web_sys::window() else { return };
    let wakes = Closure::<dyn FnMut()>::new(|| {
        plays();
    });
    for event in ["pointerup", "touchend", "keydown"] {
        let _ = window.add_event_listener_with_callback_and_bool(event, wakes.as_ref().unchecked_ref(), true);
    }
    // (`forget`: for as long as the page is open.)
    wakes.forget();
}

#[derive(Default)]
pub struct PageLoudspeaker {
    pieces: Vec<AudioBufferSourceNode>,
    /// When the last of them ends, by the audio engine's clock.
    ends: f64,
}

impl Loudspeaker for PageLoudspeaker {
    fn can(&self) -> Can {
        Can::Ready
    }

    fn play(&mut self, sound: &Sound) -> Result<(), Why> {
        self.stop();
        self.add(sound)
    }

    fn add(&mut self, sound: &Sound) -> Result<(), Why> {
        if sound.samples.is_empty() {
            return Ok(());
        }
        let context = plays().ok_or(Why::NotInThisBrowser)?;
        let set = || -> Result<(AudioBufferSourceNode, f64), JsValue> {
            let piece = context.create_buffer(1, sound.samples.len() as u32, sound.rate as f32)?;
            piece.copy_to_channel(&sound.samples, 0)?;
            let source = context.create_buffer_source()?;
            source.set_buffer(Some(&piece));
            source.connect_with_audio_node(&context.destination())?;
            let begins = self.ends.max(context.current_time() + AHEAD);
            source.start_with_when(begins)?;
            Ok((source, begins + f64::from(sound.lasts())))
        };
        let (source, ends) = set().map_err(|problem| Why::Failed(name_of(&problem)))?;
        self.pieces.push(source);
        self.ends = ends;
        Ok(())
    }

    fn is_playing(&self) -> bool {
        !self.pieces.is_empty() && plays().is_some_and(|context| context.current_time() < self.ends)
    }

    fn stop(&mut self) {
        for piece in self.pieces.drain(..) {
            // (One that has ended says so, and nothing is wrong.)
            #[allow(deprecated)]
            let _ = piece.stop();
            let _ = piece.disconnect();
        }
        self.ends = 0.;
    }
}

impl Drop for PageLoudspeaker {
    fn drop(&mut self) {
        self.stop();
    }
}
