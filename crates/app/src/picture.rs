//! picture.rs: a picture of what the app shows, for the chat's `screen` tools.
//!
//! ```text
//!   Viewport ──► the window as it is ──────────────────────────► one frame
//!   WholePage ─► another page or width, when one is named
//!               ─► laid out taller, until no column has more ───► a frame for each window's height of it
//!                  of it than its height
//!   then: the frames under one another, made small enough to send, and an outline in words
//! ```
//!
//! The page is laid out by the same `Probe` that `dry --check` lays pages out with, so an element
//! says where it landed the same way in both.

use base64::Engine as _;
use base64::prelude::BASE64_STANDARD;
use engine::{Picture, Said};
use gpui::{AnyWindowHandle, AsyncApp, Bounds, Pixels, Window};
use image::imageops::{self, FilterType};
use image::{DynamicImage, ImageFormat, RgbImage, RgbaImage};

use crate::desk::Shot;
use crate::view::{self, Probe};

/// A page longer than this, in px, is cut there: more would be too small to read.
const MOST_DOWN: f32 = 12_000.;
/// How often a page is laid out taller before it is taken as it is.
const MOST_ROUNDS: usize = 4;
/// The most a sent picture has across and down, and in all, in px: about what a model that sees
/// takes in before it makes a picture smaller itself.
const MOST_WIDE: f32 = 1280.;
const MOST_TALL: f32 = 4096.;
const MOST_PIXELS: f32 = 1_600_000.;
/// The most lines an outline has.
const MOST_LINES: usize = 80;

/// `dry --picture`: keep a picture of the whole page shown as `file`, say what it shows, and quit.
/// The same picture the chat's model gets, for a person to look at.
#[cfg(not(target_family = "wasm"))]
pub fn keep(file: std::path::PathBuf, width: Option<f32>, cx: &mut gpui::App) {
    let Some(window) = cx.windows().first().copied() else { return };
    cx.spawn(async move |cx| {
        // (What another computer shows is there once it has said it; one that never does is a picture too.)
        for _ in 0..100 {
            if !cx.update(crate::follow::waits_for_another) {
                break;
            }
            cx.background_executor().timer(std::time::Duration::from_millis(100)).await;
        }
        let kept = take(Shot::WholePage { name: None, width }, window, cx).await.and_then(|said| {
            let png = said.picture.as_ref().and_then(|picture| picture.address.split_once(',')).map(|(_, png)| png).unwrap_or_default();
            let png = BASE64_STANDARD.decode(png).map_err(|problem| problem.to_string())?;
            std::fs::write(&file, png).map_err(|problem| format!("{}: {problem}", file.display()))?;
            Ok(said.words)
        });
        match kept {
            Ok(words) => println!("{words}"),
            Err(problem) => {
                eprintln!("{problem}");
                std::process::exit(1);
            }
        }
        std::process::exit(0);
    })
    .detach();
}

/// How the page is laid out for its picture.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Room {
    width: f32,
    height: f32,
    /// Every column whole, from its top; if not, scrolled as the person left it.
    whole: bool,
}

/// Take the picture asked for. Whatever comes of it, the app shows afterwards what it did before.
pub async fn take(shot: Shot, window: AnyWindowHandle, cx: &mut AsyncApp) -> Result<Said, String> {
    let Shot::WholePage { name, width } = shot else {
        let taken = viewport(window, cx).await;
        restore(None, window, cx);
        return taken;
    };
    let before = match name {
        Some(name) => Some(show(&name, cx)?),
        None => None,
    };
    let taken = whole_page(width, window, cx).await;
    restore(before, window, cx);
    taken
}

async fn viewport(window: AnyWindowHandle, cx: &mut AsyncApp) -> Result<Said, String> {
    let (width, height) = size(window, cx)?;
    let room = Room { width, height, whole: false };
    cx.update(|cx| probe(room, 0., cx));
    let frame = frame(window, cx).await?;
    said(&[frame], room, height, cx)
}

async fn whole_page(width: Option<f32>, window: AnyWindowHandle, cx: &mut AsyncApp) -> Result<Said, String> {
    let (window_width, window_height) = size(window, cx)?;
    let width = width.unwrap_or(window_width);
    if width > window_width {
        return Err(format!("{width}: the window is {window_width} px wide, and a page is drawn at most that wide. Ask for less, or have the person widen the window."));
    }
    let mut room = Room { width, height: window_height, whole: true };
    for _ in 0..MOST_ROUNDS {
        let more = laid_out(room, window, cx)?;
        if more < 1. || room.height >= MOST_DOWN {
            break;
        }
        room.height = (room.height + more.ceil()).min(MOST_DOWN);
    }
    let mut frames = Vec::new();
    while (frames.len() as f32) * window_height < room.height {
        let up = frames.len() as f32 * window_height;
        cx.update(|cx| probe(room, up, cx));
        frames.push(frame(window, cx).await?);
    }
    // The last frame's boxes are that much too high, and the outline is of the page.
    let up = (frames.len() - 1) as f32 * window_height;
    cx.update(|cx| cx.global_mut::<Probe>().boxes.iter_mut().for_each(|(_, bounds)| bounds.origin.y += gpui::px(up)));
    said(&frames, room, window_height, cx)
}

/// Show the page named `name`, and give what the app was asked to show before it.
fn show(name: &str, cx: &mut AsyncApp) -> Result<Option<view::Asked>, String> {
    cx.update(|cx| {
        let page = cx.global::<view::CurrentUi>().ui.page(name)?.clone();
        let before = cx.try_global::<view::Asked>().map(|asked| view::Asked(asked.0.clone()));
        cx.set_global(view::Asked(Some(page)));
        crate::reload(cx)?;
        Ok(before)
    })
}

/// The window as it was. `before`: another page was shown, and this was asked for before it.
fn restore(before: Option<Option<view::Asked>>, window: AnyWindowHandle, cx: &mut AsyncApp) {
    cx.update(|cx| {
        if cx.has_global::<Probe>() {
            cx.remove_global::<Probe>();
        }
        if let Some(before) = before {
            cx.set_global(before.unwrap_or(view::Asked(None)));
            if let Err(problem) = crate::reload(cx) {
                crate::report(&format!("state not read again: {problem}"));
            }
        }
    });
    // It fails only when the window was closed, and then nothing is left to draw.
    let _ = window.update(cx, |_, window, _| window.refresh());
}

fn size(window: AnyWindowHandle, cx: &mut AsyncApp) -> Result<(f32, f32), String> {
    window.update(cx, |_, window, cx| view::room(window, cx)).map(|(across, down)| (f32::from(across), f32::from(down))).map_err(closed)
}

fn closed(problem: impl std::fmt::Display) -> String {
    format!("no window is open to look at: {problem}")
}

/// From here on the page is laid out in `room`, `up` px higher than the window's top.
fn probe(room: Room, up: f32, cx: &mut gpui::App) {
    cx.set_global(Probe { up, whole: room.whole, ..Probe::of(room.width, room.height) });
}

/// Lay the page out in `room` without showing it, and give how much more height its columns want.
fn laid_out(room: Room, window: AnyWindowHandle, cx: &mut AsyncApp) -> Result<f32, String> {
    cx.update(|cx| probe(room, 0., cx));
    window.update(cx, |_, window, cx| draw(window, cx)).map_err(closed)?;
    Ok(cx.update(|cx| cx.global::<Probe>().columns.iter().map(|column| f32::from(column.max_offset().y)).fold(0., f32::max)))
}

fn draw(window: &mut Window, cx: &mut gpui::App) {
    window.refresh();
    window.draw(cx).clear(cx);
}

/// One frame of the window, drawn now.
#[cfg(target_os = "macos")]
async fn frame(window: AnyWindowHandle, cx: &mut AsyncApp) -> Result<RgbaImage, String> {
    let drawn = window.update(cx, |_, window, cx| {
        draw(window, cx);
        window.render_to_image()
    });
    drawn.map_err(closed)?.map_err(|problem| format!("the window could not be read: {problem}"))
}

/// One frame of the window, drawn now: the page asks for it, and reads its canvas once it is there.
#[cfg(target_family = "wasm")]
async fn frame(window: AnyWindowHandle, cx: &mut AsyncApp) -> Result<RgbaImage, String> {
    /// How often a frame is asked for before the canvas counts as unreadable: a window may leave
    /// one out, as one that is not in front does.
    const MOST_FRAMES: usize = 10;
    for _ in 0..MOST_FRAMES {
        window.update(cx, |_, window, _| window.refresh()).map_err(closed)?;
        if let Some(frame) = crate::web::canvas::next_frame().await? {
            return Ok(frame);
        }
    }
    Err("the page's canvas could not be read".to_string())
}

#[cfg(not(any(target_os = "macos", target_family = "wasm")))]
async fn frame(_: AnyWindowHandle, _: &mut AsyncApp) -> Result<RgbaImage, String> {
    Err("this system's window cannot be read; pictures are taken on a Mac and in a browser".to_string())
}

/// The frames as one picture, and what it shows in words.
fn said(frames: &[RgbaImage], room: Room, window_height: f32, cx: &mut AsyncApp) -> Result<Said, String> {
    let picture = joined(frames, room, window_height);
    let mut png = std::io::Cursor::new(Vec::new());
    let (wide, tall) = picture.dimensions();
    DynamicImage::ImageRgb8(picture).write_to(&mut png, ImageFormat::Png).map_err(|problem| format!("the picture could not be written: {problem}"))?;
    let address = format!("data:image/png;base64,{}", BASE64_STANDARD.encode(png.into_inner()));
    let words = cx.update(|cx| {
        let page = &cx.global::<view::CurrentSource>().0.name;
        let what = if room.whole { "The whole page" } else { "What the window shows, on the page" };
        let cut = if room.height >= MOST_DOWN { ", cut there: the page is longer" } else { "" };
        let lines = outline(&cx.global::<Probe>().boxes, room);
        format!("{what} {page}, {} by {} px{cut}; the picture is {wide} by {tall}.\nWhere each element is, in px (left, top, width, height); app.read(page, {page}) gives their words:\n{lines}", room.width, room.height)
    });
    Ok(Said { words, picture: Some(Picture { address }) })
}

/// The frames under one another, as one picture of `room`, small enough to send.
fn joined(frames: &[RgbaImage], room: Room, window_height: f32) -> RgbImage {
    let scale = smaller(room.width, room.height);
    let at = |px: f32| (px * scale).round() as u32;
    let mut whole = RgbImage::new(at(room.width).max(1), at(room.height).max(1));
    for (n, frame) in frames.iter().enumerate() {
        let (top, bottom) = (n as f32 * window_height, ((n + 1) as f32 * window_height).min(room.height));
        // A frame has more than one pixel for each px on a fine screen.
        let fine = frame.height() as f32 / window_height;
        let part = imageops::crop_imm(frame, 0, 0, ((room.width * fine) as u32).min(frame.width()), (((bottom - top) * fine) as u32).min(frame.height())).to_image();
        let (wide, tall) = (whole.width(), at(bottom).saturating_sub(at(top)).max(1));
        let part = DynamicImage::ImageRgba8(imageops::resize(&part, wide, tall, FilterType::Triangle)).to_rgb8();
        imageops::replace(&mut whole, &part, 0, i64::from(at(top)));
    }
    whole
}

/// How much smaller a picture of this many px is made.
fn smaller(width: f32, height: f32) -> f32 {
    let area = (MOST_PIXELS / (width * height)).sqrt();
    [1., MOST_WIDE / width, MOST_TALL / height, area].into_iter().fold(1., f32::min)
}

/// Each element that is in `room` and how it lies there, a line each.
fn outline(boxes: &[(String, Bounds<Pixels>)], room: Room) -> String {
    let inside = |bounds: &Bounds<Pixels>| f32::from(bounds.bottom()) > 0. && f32::from(bounds.top()) < room.height && f32::from(bounds.size.width) >= 1. && f32::from(bounds.size.height) >= 1.;
    let line = |(id, bounds): &(String, Bounds<Pixels>)| {
        let [left, top, width, height] = [bounds.left(), bounds.top(), bounds.size.width, bounds.size.height].map(|px| f32::from(px).round());
        format!("{id}: {left}, {top}, {width}, {height}")
    };
    let shown: Vec<String> = boxes.iter().filter(|(_, bounds)| inside(bounds)).map(line).collect();
    let more = shown.len().saturating_sub(MOST_LINES);
    let mut lines: Vec<String> = shown.into_iter().take(MOST_LINES).collect();
    if more > 0 {
        lines.push(format!("and {more} more"));
    }
    lines.join("\n")
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;
    use gpui::{point, px, size};
    use image::Rgba;

    #[test]
    fn frames_are_joined_in_order_and_the_last_is_cut_at_the_pages_end() {
        let frame = |shade: u8| RgbaImage::from_pixel(400, 200, Rgba([shade, shade, shade, 255]));
        // A fine screen: 200 by 100 px in twice as many pixels; the page is narrower and 250 long.
        let whole = joined(&[frame(10), frame(20), frame(30)], Room { width: 120., height: 250., whole: true }, 100.);
        assert_eq!(whole.dimensions(), (120, 250));
        let shades: Vec<u8> = [0, 99, 100, 199, 200, 249].map(|y| whole.get_pixel(60, y).0[0]).to_vec();
        assert_eq!(shades, [10, 10, 20, 20, 30, 30]);
    }

    #[test]
    fn a_large_picture_is_made_small_enough_to_send_and_a_small_one_stays() {
        assert_eq!(smaller(390., 800.), 1.);
        for (width, height) in [(2560., 1440.), (1120., 12_000.), (320., 12_000.)] {
            let scale = smaller(width, height);
            assert!(width * scale <= MOST_WIDE && height * scale <= MOST_TALL + 1. && width * height * scale * scale <= MOST_PIXELS * 1.001, "{width} by {height}: {scale}");
        }
    }

    #[test]
    fn an_outline_leaves_out_what_is_not_in_the_picture_and_says_how_much_more_there_is() {
        let room = Room { width: 400., height: 300., whole: false };
        let at = |top: f32| Bounds::new(point(px(10.), px(top)), size(px(50.), px(20.)));
        assert_eq!(outline(&[("content/1 (button)".into(), at(12.4)), ("content/2 (label)".into(), at(900.))], room), "content/1 (button): 10, 12, 50, 20");
        let many: Vec<_> = (0..90).map(|n| (format!("{n}"), at(1.))).collect();
        assert!(outline(&many, room).ends_with("\nand 10 more"));
    }
}
