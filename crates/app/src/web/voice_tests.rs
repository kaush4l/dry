//! The browser's listener and speaker in a real browser, over stand-ins for its recogniser and its
//! voices: what a test says is said through the browser's own events. Of microphones it has Chrome's
//! made-up one, which beeps (`webdriver.json` asks for it), so nobody is asked and nothing is heard.

use dry_core::voice::{Can, Heard, Listen, Listener, Said, Say, Speaker, Why};
use wasm_bindgen_futures::JsFuture;
use wasm_bindgen_futures::js_sys::{Promise, eval};
use wasm_bindgen_test::wasm_bindgen_test;

use super::listener::Page;
use super::speaker::PageVoice;

/// A recogniser that says what the test tells it to, a language of its own on the device, two voices
/// of which one is far away, and a microphone that is a tone.
const STAND_INS: &str = r#"
  window.asked = []; window.spoken = [];
  window.SpeechRecognition = class {
    static async available({ langs }) { return langs[0] === "es-ES" ? "available" : "downloadable"; }
    start() { window.recogniser = this; asked.push(["start", this.lang, !!this.processLocally]); }
    stop() { asked.push(["stop"]); this.say([["and the end", true]]); this.onend?.({}); }
    abort() {}
    say(results, from = 0) {
      const list = results.map(([transcript, isFinal]) => ({ 0: { transcript }, isFinal, length: 1 }));
      this.onresult?.({ resultIndex: from, results: list });
    }
  };
  const voices = [["Far", "en-US", false], ["Near", "en-GB", true]];
  const listed = voices.map(([name, lang, localService]) => ({ name, lang, localService, voiceURI: name, default: false }));
  window.SpeechSynthesisUtterance = class { constructor(text) { this.text = text; } };
  Object.defineProperty(window, "speechSynthesis", { configurable: true, value: {
    getVoices: () => listed, cancel() { spoken.push("cancel"); },
    speak(words) { window.words = words; spoken.push([words.text, words.voice.name, words.rate]); },
  } });
  Object.defineProperty(navigator, "mediaDevices", { configurable: true, value: { getUserMedia: async () => {
    if (window.refuses) throw new DOMException("no", "NotAllowedError");
    const context = new AudioContext(), tone = context.createOscillator(), out = context.createMediaStreamDestination();
    tone.connect(out); tone.start(); window.stream = out.stream; return out.stream;
  } } });
"#;

fn js(code: &str) -> String {
    eval(code).expect("the stand-ins run").as_string().unwrap_or_default()
}

async fn wait(milliseconds: i32) {
    let waited = Promise::new(&mut |done, _| {
        web_sys::window().expect("a page").set_timeout_with_callback_and_timeout_and_arguments_0(&done, milliseconds).expect("a timer");
    });
    let _ = JsFuture::from(waited).await;
}

fn words(words: &str, is_final: bool) -> Heard {
    Heard::Words { words: words.into(), is_final }
}

/// What came, without the levels.
fn heard(page: &mut Page) -> Vec<Heard> {
    page.heard().into_iter().filter(|heard| !matches!(heard, Heard::Level(_))).collect()
}

/// (One test, since the stand-ins are the page's own, and a browser may be told of them once.)
#[wasm_bindgen_test]
async fn a_browser_hears_says_and_stops_as_the_app_needs() {
    js(STAND_INS);
    let mut page = Page::new();
    wait(50).await;
    assert_eq!(page.can("en-US"), Can::WillAsk);
    assert!(page.goes_to("en-US").is_some() && page.goes_to("es-ES").is_none(), "only what is on the device already stays on it");

    let ask = |language: &str| Listen { language: language.into(), expects: vec!["hey dry".into()], is_long: false, goes_on: false };
    page.start(&ask("es-ES")).unwrap();
    js("recogniser.say([['hola', true], [' que', false], [' tal', false]])");
    assert_eq!(heard(&mut page), [words("hola", true), words("que tal", false)]);
    wait(600).await;
    assert!(page.heard().iter().any(|heard| matches!(heard, Heard::Level(level) if (0. ..=1.).contains(level))), "the level comes from the microphone");
    assert_eq!(page.can("es-ES"), Can::Ready);
    // It ends by itself: what was being said is kept, and it goes on.
    js("recogniser.onend({})");
    assert_eq!(heard(&mut page), [words("que tal", true)]);
    page.stop();
    assert_eq!(js("stream.getTracks()[0].readyState"), "ended", "the microphone is closed at once");
    assert_eq!(heard(&mut page), [words("and the end", true), Heard::Ended(None)]);
    assert_eq!(js("JSON.stringify(asked)"), r#"[["start","es-ES",true],["start","es-ES",true],["stop"]]"#);

    for (error, why) in [("network", Why::NotReached), ("audio-capture", Why::NoMicrophone), ("language-not-supported", Why::NotThisLanguage("English, United States".into()))] {
        page.start(&ask("en-US")).unwrap();
        js(&format!("recogniser.onerror({{ error: '{error}' }}); recogniser.onend({{}})"));
        assert_eq!(heard(&mut page), [Heard::Ended(Some(why))], "{error}");
    }
    assert!(js("JSON.stringify(asked.at(-1))").contains("false"), "nothing says that it stays here when it does not");
    js("window.refuses = true");
    page.start(&ask("en-US")).unwrap();
    wait(50).await;
    js("recogniser.onend({})");
    assert_eq!(heard(&mut page), [Heard::Ended(Some(Why::MicrophoneOff))]);

    // The browser's own microphone, which is made up here: it beeps about once a second.
    js("window.refuses = false; delete navigator.mediaDevices");
    page.start(&ask("en-US")).unwrap();
    let mut loudest: f32 = 0.;
    for _ in 0..40 {
        wait(50).await;
        loudest = page.heard().into_iter().filter_map(|heard| if let Heard::Level(level) = heard { Some(level) } else { None }).fold(loudest, f32::max);
    }
    assert!(loudest > 0.05, "the beep moves the waveform: {loudest}");
    drop(page);

    let mut voice = PageVoice::new();
    assert_eq!(voice.can(), Can::Ready);
    assert_eq!(voice.voices().into_iter().map(|voice| voice.name).collect::<Vec<_>>(), ["Near"], "one that sends the words away is not offered");
    let say = |words: &str, language: &str| Say { words: words.into(), language: language.into(), voice: Some("Far".into()), speed: 1.5, options: Vec::new() };
    voice.say(&say("Sí, one.", "en-US")).unwrap();
    js("words.onstart({}); words.onboundary({ charIndex: 4 }); words.onend({})");
    assert_eq!(voice.said(), [Said::Began, Said::At(5), Said::Ended]);
    voice.say(&say("Two.", "en-US")).unwrap();
    js("window.old = words");
    voice.stop();
    js("old.onend?.({})");
    assert_eq!(voice.said(), []);
    assert_eq!(voice.say(&say("Drei.", "de-DE")), Err(Why::NoVoice));
    assert_eq!(js("JSON.stringify(spoken)"), r#"[["Sí, one.","Near",1.5],"cancel",["Two.","Near",1.5],"cancel"]"#);
}
