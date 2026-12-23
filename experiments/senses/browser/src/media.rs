//! media.rs: what comes from a device while it is open: camera, film, screen, microphone.

use channels::sound::{self, Clip, SPEECH_RATE};
use channels::{Ask, Got, Sense, Soon, State};
use js_sys::{Array, ArrayBuffer, Object, Uint8Array};
use wasm_bindgen::JsCast;
use web_sys::{
    AudioBuffer, AudioContext, Blob, BlobEvent, CanvasRenderingContext2d, DisplayMediaStreamConstraints, HtmlCanvasElement, HtmlVideoElement, MediaDeviceInfo,
    MediaDeviceKind, MediaRecorder, MediaStream, MediaStreamConstraints, PermissionState, PermissionStatus,
};

use crate::page::{Opened, devices, document, event, has, navigator, now, pause, said, set, wait_for};

/// A camera's first frames are dark while it finds the light.
const FRAMES_TO_SKIP: i32 = 400;
/// How often the level is measured, in milliseconds.
const METER_EVERY: i32 = 50;

pub struct Camera;
pub struct Film;
pub struct Screen;
pub struct Microphone;

impl Sense for Camera {
    fn name(&self) -> &'static str {
        "camera"
    }

    fn state(&self) -> Soon<'_, State> {
        Box::pin(device_state("camera", MediaDeviceKind::Videoinput))
    }

    fn run<'a>(&'a self, _: &'a Ask) -> Soon<'a, Result<Got, String>> {
        Box::pin(async {
            let opened = open("the camera", true, false).await?;
            still(&opened, FRAMES_TO_SKIP).await
        })
    }
}

impl Sense for Film {
    fn name(&self) -> &'static str {
        "film"
    }

    fn state(&self) -> Soon<'_, State> {
        Box::pin(device_state("camera", MediaDeviceKind::Videoinput))
    }

    fn run<'a>(&'a self, ask: &'a Ask) -> Soon<'a, Result<Got, String>> {
        Box::pin(async {
            let opened = open("the camera", true, false).await?;
            let settings = opened.track()?.get_settings();
            let (blob, seconds) = record(&opened, ask.seconds, |_| {}).await?;
            let size = format!("{} × {}", settings.get_width().unwrap_or(0), settings.get_height().unwrap_or(0));
            Ok(Got::of(plain(&blob.type_()), bytes(&blob).await?).with("picture", size).with("length", format!("{seconds:.1} s")))
        })
    }
}

impl Sense for Screen {
    fn name(&self) -> &'static str {
        "screen"
    }

    fn state(&self) -> Soon<'_, State> {
        Box::pin(async {
            match devices() {
                Err(why) => State::NotHere(why),
                Ok(devices) if !has(&devices, "getDisplayMedia") => State::NotHere("this browser takes no picture of a screen (phones do not)".into()),
                Ok(_) => State::WillAsk("you pick the tab, window or screen, each time".into()),
            }
        })
    }

    fn run<'a>(&'a self, _: &'a Ask) -> Soon<'a, Result<Got, String>> {
        Box::pin(async {
            let wanted = DisplayMediaStreamConstraints::new();
            let picture = Object::new();
            // Offers a tab first: it shows the least of what else is open. The person may still pick more.
            set(&picture, "displaySurface", "browser");
            wanted.set_video(&picture);
            set(&wanted, "selfBrowserSurface", "include");
            let stream: MediaStream = wait_for(devices()?.get_display_media_with_constraints(&wanted)).await?.unchecked_into();
            let opened = Opened::new(stream, "a picture of the screen");
            let picked = js_sys::Reflect::get(&opened.track()?.get_settings(), &"displaySurface".into()).ok().and_then(|kind| kind.as_string());
            Ok(still(&opened, 0).await?.with("picked", picked.unwrap_or("not said".into())))
        })
    }
}

impl Sense for Microphone {
    fn name(&self) -> &'static str {
        "microphone"
    }

    fn state(&self) -> Soon<'_, State> {
        Box::pin(device_state("microphone", MediaDeviceKind::Audioinput))
    }

    fn run<'a>(&'a self, ask: &'a Ask) -> Soon<'a, Result<Got, String>> {
        Box::pin(async {
            let opened = open("the microphone", false, true).await?;
            let context = AudioContext::new().map_err(said)?;
            let heard = listen(&opened, &context, ask.seconds).await;
            // Closed whatever came: a page may have only a few of these.
            wait_for(context.close()).await?;
            heard
        })
    }
}

async fn listen(opened: &Opened, context: &AudioContext, seconds: f32) -> Result<Got, String> {
    let analyser = context.create_analyser().map_err(said)?;
    let source = context.create_media_stream_source(&opened.stream).map_err(said)?;
    source.connect_with_audio_node(&analyser).map_err(said)?;
    let meter = document().get_element_by_id("meter");
    let mut samples = vec![0.0f32; analyser.fft_size() as usize];
    let mut loudest = f32::MIN;
    let (blob, _) = record(opened, seconds, |_| {
        analyser.get_float_time_domain_data(&mut samples);
        let level = sound::level(&samples);
        loudest = loudest.max(level);
        if let Some(meter) = &meter {
            // Only the bar: a level that cannot be shown must not stop the recording.
            let _ = meter.set_attribute("value", &sound::as_bar(level).to_string());
        }
    })
    .await?;
    let packed: ArrayBuffer = wait_for(Ok(blob.array_buffer())).await?.unchecked_into();
    let decoded: AudioBuffer = wait_for(context.decode_audio_data(&packed)).await?.unchecked_into();
    let clip = Clip { rate: decoded.sample_rate() as u32, samples: decoded.get_channel_data(0).map_err(said)? };
    let clip = clip.at_rate(SPEECH_RATE);
    Ok(Got::of("audio/wav", clip.wav())
        .with("length", format!("{:.1} s", clip.seconds()))
        .with("level", format!("{:.0} dB", clip.level()))
        .with("peak", format!("{:.0} dB", clip.peak()))
        .with("loudest on the meter", format!("{loudest:.0} dB")))
}

/// What the browser says now. A browser that cannot say (some do not for a camera) will ask.
async fn device_state(permission: &str, kind: MediaDeviceKind) -> State {
    let devices = match devices() {
        Ok(devices) => devices,
        Err(why) => return State::NotHere(why),
    };
    if let Ok(list) = wait_for(devices.enumerate_devices()).await {
        let is_there = Array::from(&list).iter().any(|device| device.unchecked_into::<MediaDeviceInfo>().kind() == kind);
        if !is_there {
            return State::NotHere(format!("the browser sees no {permission}"));
        }
    }
    permission_state(permission).await
}

pub async fn permission_state(permission: &str) -> State {
    let will_ask = || State::WillAsk(format!("the browser asks before this page may use the {permission}"));
    let Ok(permissions) = navigator().permissions() else { return will_ask() };
    let query = Object::new();
    set(&query, "name", permission);
    let Ok(status) = wait_for(permissions.query(&query)).await else { return will_ask() };
    match status.unchecked_into::<PermissionStatus>().state() {
        PermissionState::Granted => State::Ready,
        PermissionState::Denied => State::Refused(format!("the {permission} is off for this page; the browser's site settings turn it on")),
        _ => will_ask(),
    }
}

async fn open(says: &str, picture: bool, sound: bool) -> Result<Opened, String> {
    let wanted = MediaStreamConstraints::new();
    wanted.set_video(&picture.into());
    wanted.set_audio(&sound.into());
    let stream = wait_for(devices()?.get_user_media_with_constraints(&wanted)).await?;
    Ok(Opened::new(stream.unchecked_into(), says))
}

/// One frame of an open device, as a picture.
async fn still(opened: &Opened, skip: i32) -> Result<Got, String> {
    let video: HtmlVideoElement = document().create_element("video").map_err(said)?.unchecked_into();
    video.set_muted(true);
    video.set_src_object(Some(&opened.stream));
    wait_for(video.play()).await?;
    pause(skip).await;
    let (width, height) = (video.video_width(), video.video_height());
    if width == 0 || height == 0 {
        return Err("the device opened but gave no picture".into());
    }
    let canvas: HtmlCanvasElement = document().create_element("canvas").map_err(said)?.unchecked_into();
    canvas.set_width(width);
    canvas.set_height(height);
    let brush: CanvasRenderingContext2d = canvas.get_context("2d").map_err(said)?.ok_or("this browser draws no canvas")?.unchecked_into();
    brush.draw_image_with_html_video_element(&video, 0.0, 0.0).map_err(said)?;
    video.set_src_object(None);
    let address = canvas.to_data_url_with_type("image/png").map_err(said)?;
    Ok(Got::of("image/png", channels::got::from_address(&address)?).with("picture", format!("{width} × {height}")))
}

/// Records what is open for this long, calling `each` as it goes. Gives the clip and its true length.
async fn record(opened: &Opened, seconds: f32, mut each: impl FnMut(f32)) -> Result<(Blob, f32), String> {
    let recorder = MediaRecorder::new_with_media_stream(&opened.stream).map_err(said)?;
    recorder.start().map_err(said)?;
    let started = now();
    let mut passed = 0.0;
    while passed < seconds {
        each(passed);
        pause(METER_EVERY).await;
        passed = ((now() - started) / 1000.0) as f32;
    }
    recorder.stop().map_err(said)?;
    let came: BlobEvent = event(&recorder, &["dataavailable"], 5_000).await?.unchecked_into();
    Ok((came.data().ok_or("the recorder gave nothing")?, passed))
}

pub async fn bytes(blob: &Blob) -> Result<Vec<u8>, String> {
    let buffer = wait_for(Ok(blob.array_buffer())).await?;
    Ok(Uint8Array::new(&buffer).to_vec())
}

/// `video/webm;codecs=vp8` → `video/webm`.
fn plain(mime: &str) -> &str {
    mime.split(';').next().unwrap_or(mime)
}
