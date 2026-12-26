//! The pictures an `image` shows (`ui/elements/image.md`), each kept with
//! its element between frames.
//!
//! ```text
//!   source ──► Shown::of ─┬─ one a theme ships, one a run made, or carried by its address ──► Here: drawn
//!                         ├─ on the web ──► Waits: a box ── press ──► load ─┬─► Here
//!                         │                      ▲                          │
//!                         │                      └── why it did not come ◄──┘
//!                         └─ no picture ──► Wrong: a sentence
//! ```
//!
//! Nothing here asks the web for anything until the person presses: a
//! model writes the address, and what an address says (`?said=…`) is told
//! to its server the moment it is asked. A press asks that one address,
//! with no cookie, no key, and nothing about the page it is on.
//!
//! What came, from the web or from the model, is only ever read as a
//! picture: its first bytes say which kind, whatever the server or the
//! address called it. A drawing (SVG) that names another picture is
//! refused, since the library that draws it would read that one from this
//! machine's files; and one that would take too long is too (`drawing.rs`).

mod drawing;

use std::sync::Arc;

use base64::Engine as _;
use base64::alphabet;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
use dry_core::ui::reply::Picture;
use gpui::{App, AppContext as _, Entity, Image, ImageFormat, SharedString};

use crate::background::MOST_PICTURE_SIDE;

/// The most bytes of a picture from the web.
const MOST_OF_A_PICTURE: usize = 20 * 1024 * 1024;

/// What an image element shows now.
pub enum Shown {
    Here(Arc<Image>),
    /// On the web: not asked for yet, being loaded, or, with a problem, not
    /// come when it was asked for.
    Waits { problem: Option<SharedString>, loading: bool },
    /// Nothing to show, and why.
    Wrong(SharedString),
}

impl Shown {
    /// What a source shows before anybody presses anything.
    fn of(source: &str) -> Shown {
        if let Some(picture) = crate::instances::pictures::named(source) {
            return Shown::Here(picture);
        }
        let came = match Picture::of(source) {
            Ok(Picture::Web { .. }) => return Shown::Waits { problem: None, loading: false },
            Ok(Picture::Shipped(bytes)) => read(bytes.to_vec()),
            Ok(Picture::Carried(address)) => carried(address).and_then(read),
            Ok(Picture::Drawn(drawing)) => read(drawing.as_bytes().to_vec()),
            Err(problem) => Err(problem),
        };
        came.map_or_else(|problem| Shown::Wrong(problem.into()), Shown::Here)
    }
}

/// The picture `source` names, kept for one element. What was decoded for
/// it goes when the element does.
pub fn kept(source: &str, cx: &mut App) -> Entity<Shown> {
    cx.new(|cx| {
        cx.on_release(|shown: &mut Shown, cx| {
            if let Shown::Here(picture) = shown {
                picture.clone().remove_asset(cx);
            }
        })
        .detach();
        Shown::of(source)
    })
}

/// Whether a drawing can be drawn, by drawing it small.
pub fn drawn(drawing: &str) -> Result<(), String> {
    const SMALL: gpui::DevicePixels = gpui::DevicePixels(128);
    let picture = read(drawing.as_bytes().to_vec())?;
    let renderer = gpui::SvgRenderer::new(Arc::new(()));
    let drawn = renderer.parse_svg(picture.bytes()).and_then(|parsed| renderer.render_parsed(&parsed, gpui::SvgSize::Size(gpui::size(SMALL, SMALL))));
    drawn.map(|_| ()).map_err(|problem| format!("this drawing cannot be drawn: {problem}"))
}

/// What of a picture this target cannot draw, in a sentence. In a browser
/// GPUI's drawing library has no fonts, so the words in an SVG are missing.
pub fn missing(picture: &Image) -> Option<&'static str> {
    let words = picture.format() == ImageFormat::Svg && picture.bytes().windows(5).any(|part| part == b"<text");
    (cfg!(target_family = "wasm") && words).then_some("This drawing has words in it, which are not shown in a browser.")
}

/// Ask the web for the picture at `address`: the person pressed.
pub fn load(address: &str, shown: &Entity<Shown>, cx: &mut App) {
    shown.update(cx, |shown, cx| {
        *shown = Shown::Waits { problem: None, loading: true };
        cx.notify();
    });
    let address = address.to_string();
    // On a computer another thread waits for the server; a page awaits its own fetch.
    #[cfg(not(target_family = "wasm"))]
    let came = cx.background_spawn(async move { dry_agent::transport::picture(&address, MOST_OF_A_PICTURE).and_then(read) });
    #[cfg(target_family = "wasm")]
    let came = async move { crate::web::picture(&address, MOST_OF_A_PICTURE).await.and_then(read) };
    let shown = shown.downgrade();
    cx.spawn(async move |cx| {
        let came = came.await;
        // As the chat's `work` does: a page's fetch can wake this while the
        // app is busy drawing, and a timer of no length lets that finish.
        cx.background_executor().timer(std::time::Duration::ZERO).await;
        // (`Err`: the element is gone, and nobody waits for its picture.)
        let _ = shown.update(cx, |shown, cx| {
            *shown = came.map_or_else(|problem| Shown::Waits { problem: Some(problem.into()), loading: false }, Shown::Here);
            cx.notify();
        });
    })
    .detach();
}

/// The bytes a `data:image/...` address carries: in base64 when it says
/// so, else as text with some letters written `%23`.
pub fn carried(address: &str) -> Result<Vec<u8>, String> {
    let (about, carries) = address.split_once(',').ok_or("This picture's address carries no picture: a comma comes before it.")?;
    if !about.ends_with(";base64") {
        return Ok(unescaped(carries));
    }
    // (Lenient on the `=` at its end, which models leave out.)
    let lenient = GeneralPurpose::new(&alphabet::STANDARD, GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent));
    lenient.decode(carries.trim()).map_err(|problem| format!("This picture's base64 text cannot be read: {problem}."))
}

/// `%23` made `#`. A `%` with no two hex digits after it stays one:
/// `width='100%'` is written so by hand.
fn unescaped(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let digit = |at: usize| bytes.get(at).and_then(|byte| char::from(*byte).to_digit(16));
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        match (bytes[at], digit(at + 1), digit(at + 2)) {
            (b'%', Some(high), Some(low)) => {
                out.push((high * 16 + low) as u8);
                at += 3;
            }
            (byte, ..) => {
                out.push(byte);
                at += 1;
            }
        }
    }
    out
}

/// Bytes as a picture GPUI can draw, or why they are none.
pub(crate) fn read(bytes: Vec<u8>) -> Result<Arc<Image>, String> {
    let unreadable = "This is not a picture the app can read (PNG, JPEG, GIF, WebP or SVG).";
    let format = match &bytes[..] {
        [0x89, b'P', b'N', b'G', ..] => ImageFormat::Png,
        [0xff, 0xd8, 0xff, ..] => ImageFormat::Jpeg,
        [b'G', b'I', b'F', b'8', ..] => ImageFormat::Gif,
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => ImageFormat::Webp,
        _ => ImageFormat::Svg,
    };
    if format == ImageFormat::Svg {
        let drawing = std::str::from_utf8(&bytes).ok().filter(|text| text.contains("<svg")).ok_or(unreadable)?;
        let bytes = drawable(drawing)?.into_bytes();
        return Ok(Arc::new(Image::from_bytes(format, bytes)));
    }
    // Only the header is read here, so one too large is never decoded.
    let sides = image::ImageReader::new(std::io::Cursor::new(&bytes)).with_guessed_format().ok().and_then(|reader| reader.into_dimensions().ok());
    let (width, height) = sides.ok_or(unreadable)?;
    if width > MOST_PICTURE_SIDE || height > MOST_PICTURE_SIDE {
        return Err(format!("This picture is {width} × {height}; the app draws one of at most {MOST_PICTURE_SIDE} on each side."));
    }
    Ok(Arc::new(Image::from_bytes(format, bytes)))
}

/// A drawing the app may draw: one that names no other picture (the
/// library would open it, from this machine's files) and defines no
/// words of its own (an entity could spell such a name), and is of a size
/// and a number of shapes that are drawn in no time. One with no namespace is given it: models leave it out, and nothing is drawn then.
pub fn drawable(drawing: &str) -> Result<String, String> {
    if drawing.contains("<!DOCTYPE") || drawing.contains("<!ENTITY") {
        return Err("This drawing defines words of its own (DOCTYPE), which the app does not read.".to_string());
    }
    let named = |tag: &str| tag.split(|letter: char| letter.is_whitespace() || letter == '>' || letter == '/').next().and_then(|name| name.rsplit(':').next()).map(str::to_lowercase);
    if drawing.split('<').skip(1).any(|tag| matches!(named(tag).as_deref(), Some("image" | "feimage"))) {
        return Err("This drawing has another picture inside it, which the app does not open.".to_string());
    }
    let drawing = drawing::bounded(drawing)?;
    Ok(if drawing.contains("http://www.w3.org/2000/svg") { drawing } else { drawing.replacen("<svg", "<svg xmlns=\"http://www.w3.org/2000/svg\"", 1) })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(target_family = "wasm")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    /// One red dot, as a PNG in base64, with no `=` at its end.
    const DOT: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg";

    fn format(source: &str) -> Result<ImageFormat, String> {
        match Shown::of(source) {
            Shown::Here(picture) => Ok(picture.format()),
            Shown::Waits { .. } => Err("waits".into()),
            Shown::Wrong(problem) => Err(problem.to_string()),
        }
    }

    #[test]
    fn what_the_app_holds_is_drawn_at_once_and_what_is_on_the_web_waits() {
        assert_eq!(format("pebbles-light"), Ok(ImageFormat::Jpeg));
        assert_eq!(format(DOT), Ok(ImageFormat::Png));
        assert_eq!(format("data:image/svg+xml,<svg width='100%'><circle r='9' fill='%23ff0000'/></svg>"), Ok(ImageFormat::Svg));
        assert_eq!(format("<svg><circle r='9'/></svg>"), Ok(ImageFormat::Svg));
        assert_eq!(format("https://example.org/cat.png"), Err("waits".into()));
    }

    /// Through GPUI's own decoder, on this target: a picture, and a drawing.
    #[test]
    fn what_was_read_is_decoded_to_pixels() {
        let size = |source: &str| {
            let Shown::Here(picture) = Shown::of(source) else { panic!("{source}: not here") };
            let decoded = picture.to_image_data(gpui::SvgRenderer::new(Arc::new(()))).unwrap_or_else(|why| panic!("{source}: {why}"));
            let size = decoded.size(0);
            (size.width.0, size.height.0)
        };
        assert_eq!(size(DOT), (1, 1));
        assert_eq!(size("pebbles-light"), (1920, 1200));
        // (GPUI draws an SVG at twice its size.)
        assert_eq!(size("data:image/svg+xml,<svg width='20' height='10'><circle r='9' fill='%23ff0000'/></svg>"), (40, 20));
    }

    #[test]
    fn letters_written_with_a_percent_are_read_and_a_percent_stays() {
        assert_eq!(unescaped("%3Csvg width='100%' fill='%23fff'"), b"<svg width='100%' fill='#fff'");
    }

    /// The library that draws an SVG opens a file it names.
    #[test]
    fn a_drawing_cannot_open_a_file_of_this_machine() {
        for inside in ["<image href='/etc/hosts'/>", "<x:image href='a.png'/>", "<feImage href='a.png'/>", "<image\n href='a.png'/>"] {
            assert!(format(&format!("<svg>{inside}</svg>")).unwrap_err().contains("another picture inside it"), "{inside}");
        }
        assert!(format("<svg><!DOCTYPE x [<!ENTITY a '&#60;image/>'>]>&a;</svg>").is_err());
    }

    #[test]
    fn what_is_no_picture_is_said() {
        assert!(format("data:image/png;base64,aGVsbG8").unwrap_err().starts_with("This is not a picture"));
        assert!(format("data:image/png;base64,!!").unwrap_err().contains("base64"));
        assert!(format("cat.png").unwrap_err().contains("is no picture"));
    }
}
