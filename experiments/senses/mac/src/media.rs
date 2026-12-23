//! media.rs: the camera and the microphone. Both ask the person once, the first time they are used, and
//! macOS shows its own dot while either is open.

use std::sync::mpsc::{Sender, channel};
use std::time::{Duration, Instant};

use block2::RcBlock;
use channels::sound::{Clip, SPEECH_RATE};
use channels::{Ask, Got, Sense, Soon, State};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{AnyThread, DefinedClass, define_class, msg_send};
use objc2_av_foundation::{
    AVAuthorizationStatus, AVCaptureDevice, AVCaptureDeviceInput, AVCapturePhoto, AVCapturePhotoCaptureDelegate, AVCapturePhotoOutput, AVCapturePhotoSettings,
    AVCaptureSession, AVMediaType, AVMediaTypeAudio, AVMediaTypeVideo,
};
use objc2_avf_audio::{AVAudioRecorder, AVFormatIDKey, AVLinearPCMBitDepthKey, AVLinearPCMIsFloatKey, AVNumberOfChannelsKey, AVSampleRateKey};
use objc2_foundation::{NSDictionary, NSError, NSNumber, NSString, NSURL};

use crate::{A_PERSON, SOON, answer};

/// A camera's first pictures are dark while it finds the light.
const FINDS_THE_LIGHT: Duration = Duration::from_millis(700);
/// Apple's name for plain, unpacked sound: the letters `lpcm`.
const PLAIN_SOUND: u32 = u32::from_be_bytes(*b"lpcm");

pub struct Camera;
pub struct Microphone;

impl Sense for Camera {
    fn name(&self) -> &'static str {
        "camera"
    }

    fn state(&self) -> Soon<'_, State> {
        Box::pin(async { device_state("camera", video()) })
    }

    fn run<'a>(&'a self, _: &'a Ask) -> Soon<'a, Result<Got, String>> {
        Box::pin(async {
            may_use("camera", video())?;
            photo()
        })
    }
}

impl Sense for Microphone {
    fn name(&self) -> &'static str {
        "microphone"
    }

    fn state(&self) -> Soon<'_, State> {
        Box::pin(async { device_state("microphone", audio()) })
    }

    fn run<'a>(&'a self, ask: &'a Ask) -> Soon<'a, Result<Got, String>> {
        Box::pin(async {
            may_use("microphone", audio())?;
            listen(ask.seconds)
        })
    }
}

fn video() -> &'static AVMediaType {
    // SAFETY: a constant of the framework, set before any code runs.
    unsafe { AVMediaTypeVideo }.expect("AVFoundation names its kinds")
}

fn audio() -> &'static AVMediaType {
    // SAFETY: as above.
    unsafe { AVMediaTypeAudio }.expect("AVFoundation names its kinds")
}

/// What macOS says now. It opens nothing and asks nobody.
fn device_state(name: &str, kind: &AVMediaType) -> State {
    // SAFETY: both only read.
    let (device, allowed) = unsafe { (AVCaptureDevice::defaultDeviceWithMediaType(kind), AVCaptureDevice::authorizationStatusForMediaType(kind)) };
    if device.is_none() {
        return State::NotHere(format!("this Mac has no {name}"));
    }
    match allowed {
        AVAuthorizationStatus::Authorized => State::Ready,
        AVAuthorizationStatus::NotDetermined => State::WillAsk(format!("macOS asks once before this app may use the {name}")),
        AVAuthorizationStatus::Restricted => State::Refused(format!("this Mac is set up so that no app may use the {name}")),
        _ => State::Refused(format!("the {name} is off for this app (System Settings, Privacy & Security)")),
    }
}

/// Asks the person when they were never asked, and waits for them.
fn may_use(name: &str, kind: &AVMediaType) -> Result<(), String> {
    match device_state(name, kind) {
        State::Ready => return Ok(()),
        State::Refused(why) | State::NotHere(why) => return Err(why),
        State::WillAsk(_) => {}
    }
    let (send, receive) = channel();
    let answered = RcBlock::new(move |yes: Bool| {
        let _ = send.send(Ok(yes.as_bool()));
    });
    // SAFETY: the block the method documents.
    unsafe { AVCaptureDevice::requestAccessForMediaType_completionHandler(kind, &answered) };
    if answer(&receive, A_PERSON, "the question")? { Ok(()) } else { Err(format!("the {name} was not allowed")) }
}

/// An open camera. Dropping it closes the camera, on every way out.
struct Session(Retained<AVCaptureSession>);

impl Drop for Session {
    fn drop(&mut self) {
        // SAFETY: stopping one that never started does nothing.
        unsafe { self.0.stopRunning() };
    }
}

fn photo() -> Result<Got, String> {
    // SAFETY: the order Apple documents: inputs and outputs, then start, then one photo; the delegate
    // is kept here until its answer has come.
    unsafe {
        let camera = AVCaptureDevice::defaultDeviceWithMediaType(video()).ok_or("this Mac has no camera")?;
        let session = Session(AVCaptureSession::new());
        let input = AVCaptureDeviceInput::deviceInputWithDevice_error(&camera).map_err(|problem| problem.localizedDescription().to_string())?;
        let output = AVCapturePhotoOutput::new();
        if !session.0.canAddInput(&input) || !session.0.canAddOutput(&output) {
            return Err("the camera is in use in a way that leaves no room for a photo".into());
        }
        session.0.addInput(&input);
        session.0.addOutput(&output);
        session.0.startRunning();
        std::thread::sleep(FINDS_THE_LIGHT);
        let (send, receive) = channel();
        let taken = PhotoTaken::new(send);
        output.capturePhotoWithSettings_delegate(&AVCapturePhotoSettings::photoSettings(), ProtocolObject::from_ref(&*taken));
        let file: Vec<u8> = answer(&receive, SOON, "the camera")?;
        let mime = if file.starts_with(&[0xFF, 0xD8]) { "image/jpeg" } else { "image/heic" };
        Ok(Got::of(mime, file).with("camera", camera.localizedName()))
    }
}

define_class!(
    // Hears the one photo and passes it on.
    #[unsafe(super(NSObject))]
    #[ivars = Sender<Result<Vec<u8>, String>>]
    struct PhotoTaken;

    unsafe impl NSObjectProtocol for PhotoTaken {}

    unsafe impl AVCapturePhotoCaptureDelegate for PhotoTaken {
        #[unsafe(method(captureOutput:didFinishProcessingPhoto:error:))]
        fn finished(&self, _output: &AVCapturePhotoOutput, photo: &AVCapturePhoto, problem: Option<&NSError>) {
            let file = unsafe { photo.fileDataRepresentation() }.map(|file| file.to_vec());
            let why = || problem.map_or("the camera gave no picture".into(), |problem| problem.localizedDescription().to_string());
            let _ = self.ivars().send(file.ok_or_else(why));
        }
    }
);

impl PhotoTaken {
    fn new(send: Sender<Result<Vec<u8>, String>>) -> Retained<Self> {
        let made = Self::alloc().set_ivars(send);
        // SAFETY: NSObject's plain init.
        unsafe { msg_send![super(made), init] }
    }
}

/// How the clip is recorded: what a speech model listens to, so nothing is changed afterwards.
fn sound_settings() -> Retained<NSDictionary<NSString, AnyObject>> {
    // SAFETY: constants of the framework.
    let keys = unsafe { [AVFormatIDKey, AVSampleRateKey, AVNumberOfChannelsKey, AVLinearPCMBitDepthKey, AVLinearPCMIsFloatKey] };
    let keys = keys.map(|key| key.expect("AVFAudio names its settings"));
    let values =
        [NSNumber::new_u32(PLAIN_SOUND), NSNumber::new_f64(SPEECH_RATE as f64), NSNumber::new_u32(1), NSNumber::new_u32(16), NSNumber::new_bool(false)];
    let values = values.map(Retained::into_super).map(Retained::into_super).map(Retained::into_super);
    NSDictionary::from_retained_objects(&keys, &values)
}

fn listen(seconds: f32) -> Result<Got, String> {
    let file = std::env::temp_dir().join(format!("dry-heard-{}.wav", std::process::id()));
    let came = record(&file, seconds);
    let wav = std::fs::read(&file);
    // The clip is given, never kept. Failing here only means it was never made.
    let _ = std::fs::remove_file(&file);
    let loudest = came?;
    let clip = Clip::from_wav(&wav.map_err(|problem| format!("the clip could not be read: {problem}"))?)?;
    Ok(Got::of("audio/wav", clip.wav())
        .with("length", format!("{:.1} s", clip.seconds()))
        .with("level", format!("{:.0} dB", clip.level()))
        .with("peak", format!("{:.0} dB", clip.peak()))
        .with("loudest on the meter", format!("{loudest:.0} dB")))
}

/// Records into the file; gives the loudest level its meter showed.
fn record(file: &std::path::Path, seconds: f32) -> Result<f32, String> {
    let url = NSURL::fileURLWithPath(&NSString::from_str(&file.to_string_lossy()));
    // SAFETY: the settings hold the types their keys document.
    unsafe {
        let recorder = AVAudioRecorder::initWithURL_settings_error(AVAudioRecorder::alloc(), &url, &sound_settings())
            .map_err(|problem| problem.localizedDescription().to_string())?;
        recorder.setMeteringEnabled(true);
        // It stops by itself at the end, even if this thread is gone.
        if !recorder.recordForDuration(seconds as f64) {
            return Err("the microphone did not start".into());
        }
        let started = Instant::now();
        let mut loudest = f32::MIN;
        while started.elapsed().as_secs_f32() < seconds {
            std::thread::sleep(Duration::from_millis(50));
            recorder.updateMeters();
            loudest = loudest.max(recorder.averagePowerForChannel(0));
        }
        recorder.stop();
        Ok(loudest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_recorder_takes_the_settings_without_opening_the_microphone() {
        // Made, never started: only `record` opens the device.
        let file = std::env::temp_dir().join(format!("dry-never-heard-{}.wav", std::process::id()));
        let url = NSURL::fileURLWithPath(&NSString::from_str(&file.to_string_lossy()));
        let made = unsafe { AVAudioRecorder::initWithURL_settings_error(AVAudioRecorder::alloc(), &url, &sound_settings()) };
        let _ = std::fs::remove_file(file);
        assert!(made.is_ok());
    }
}
