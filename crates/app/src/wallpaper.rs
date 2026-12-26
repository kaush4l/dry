//! The wallpaper: a picture of the person's, a drawing a model wrote, or one drawn here, made into
//! the picture a theme names (`picture-background`). The tool `set_wallpaper` keeps it in a theme of
//! the person's own; `wallpaper/pick.rs` is where the person picks one.
//!
//! ```text
//!   "hills"  ──► painted in the theme's own colours, one by day and one by night ─┐
//!   <svg …>  ──► drawn to pixels ─────────────────────────────────────────────────┼─► JPEG, 1 MB at most
//!   data:image/jpeg;base64,… ──► read, and made smaller when it is too large ─────┘
//! ```
//!
//! The ones drawn here are a few lines of arithmetic each, so the app carries no picture for them,
//! and each fits whatever theme is shown.

pub mod pick;
// (A browser's page has one thread, so there a pick is any other press.)
#[cfg(not(target_family = "wasm"))]
pub mod wear;

/// The tool that puts one on.
pub const TOOL: &str = "set_wallpaper";

use std::io::Cursor;
use std::sync::Arc;

use base64::Engine as _;
use base64::prelude::BASE64_STANDARD as STANDARD;
use dry_core::{ColourToken, MOST_PICTURE_BYTES, Setting, Theme, id};
use gpui::{Hsla, Rgba as Colour};
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, ImageReader, Limits, Rgb, RgbImage};
use serde_json::{Map, Value, json};

use crate::background::MOST_PICTURE_SIDE;

/// Those drawn here, by name.
pub const DRAWN: [&str; 4] = ["dawn", "hills", "aurora", "dots"];

/// The size one is drawn at, and the most a picture given is kept at: wide enough for a large
/// screen, since what is far behind glass needs no more.
const SIZE: (u32, u32) = (1920, 1200);

/// The two colours of a theme the drawn ones are painted with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tones {
    pub back: dry_core::Rgba,
    pub accent: dry_core::Rgba,
}

/// The wallpaper `source` names, as a JPEG no larger than a theme's picture may be. `tones`: the
/// colours of the variation it is for.
pub fn made(source: &str, tones: Tones) -> Result<Vec<u8>, String> {
    let source = source.trim();
    if DRAWN.contains(&source) {
        return jpeg(&painted(source, tones, SIZE));
    }
    if source.starts_with("<svg") {
        return jpeg(&from_drawing(source, tones)?);
    }
    if source.starts_with("data:image/") {
        return fitted(&crate::pictures::carried(source)?);
    }
    Err(format!("`{}` is no wallpaper: name one of {}, or give a drawing as <svg …>, or a picture as data:image/jpeg;base64,…", source.chars().take(40).collect::<String>(), DRAWN.join(", ")))
}

/// A picture of the person's as a theme may keep it: made smaller, and written again, when it is
/// larger than that.
pub fn fitted(bytes: &[u8]) -> Result<Vec<u8>, String> {
    crate::background::check(bytes)?;
    if bytes.len() as u64 <= MOST_PICTURE_BYTES {
        return Ok(bytes.to_vec());
    }
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format().map_err(|problem| problem.to_string())?;
    let mut limits = Limits::default();
    (limits.max_image_width, limits.max_image_height) = (Some(MOST_PICTURE_SIDE), Some(MOST_PICTURE_SIDE));
    reader.limits(limits);
    let picture = reader.decode().map_err(|problem| format!("this picture cannot be read: {problem}"))?;
    jpeg(&picture.resize(SIZE.0, SIZE.0, FilterType::Triangle).into_rgb8())
}

/// Written as a JPEG, a little coarser each time while it is too large to keep.
fn jpeg(picture: &RgbImage) -> Result<Vec<u8>, String> {
    for quality in [88, 76, 60, 40] {
        let mut bytes = Vec::new();
        JpegEncoder::new_with_quality(&mut bytes, quality).encode_image(picture).map_err(|problem| format!("the picture could not be written: {problem}"))?;
        if bytes.len() as u64 <= MOST_PICTURE_BYTES {
            return Ok(bytes);
        }
    }
    Err("this picture is over 1 MB however it is written".to_string())
}

/// The theme's value that names its picture.
pub const TOKEN: &str = "picture-background";

/// `source` for each variation of `theme`: the values that name the pictures, and the pictures as
/// `save_theme` takes them. A picture of the person's is the same one in all of them.
pub fn in_every_variation(source: &str, theme: &Theme) -> Result<(Vec<Value>, Map<String, Value>), String> {
    let word = word_of(source);
    let (mut values, mut pictures) = (Vec::new(), Map::new());
    for (at, variation) in theme.variations().into_iter().enumerate() {
        let name = if word == "none" || word == PICTURE { word.to_string() } else { format!("{word}-{}", at + 1) };
        let file = format!("{name}.jpg");
        if word != "none" && !pictures.contains_key(&file) {
            pictures.insert(file, STANDARD.encode(made(source, tones_of(theme, at))?).into());
        }
        values.push(json!({ "variation": variation, "token": TOKEN, "value": name }));
    }
    Ok((values, pictures))
}

/// What a picture of the person's own is called in their theme.
const PICTURE: &str = "picture";

/// The word its pictures' names begin with: a theme's picture says so which wallpaper it is.
fn word_of(source: &str) -> &str {
    match source.trim() {
        source if source.starts_with("<svg") => "drawing",
        source if source.starts_with("data:") => PICTURE,
        source => source,
    }
}

/// Whether a theme's picture of this name is one painted here, `hills-1`: it can be painted again.
pub fn is_drawn_here(picture: &str) -> bool {
    picture.split_once('-').is_some_and(|(word, number)| DRAWN.contains(&word) && number.parse::<usize>().is_ok())
}

fn tones_of(theme: &Theme, variation: usize) -> Tones {
    let colour = |token: ColourToken| match theme.value(token.0, variation).setting {
        Setting::Colour(colour) => colour,
        other => unreachable!("a colour token holds {other:?}"),
    };
    Tones { back: colour(id::COLOR_BACKGROUND_BODY), accent: colour(id::COLOR_ACCENT) }
}

// ── A drawing a model wrote ──────────────────────────────────────────────

/// The drawing's pixels, over the theme's back where it draws nothing.
fn from_drawing(drawing: &str, tones: Tones) -> Result<RgbImage, String> {
    let drawing = covering(&crate::pictures::drawable(drawing)?)?;
    let picture = gpui::Image::from_bytes(gpui::ImageFormat::Svg, drawing.into_bytes());
    let drawn = picture.to_image_data(gpui::SvgRenderer::new(Arc::new(()))).map_err(|problem| format!("this drawing cannot be drawn: {problem}"))?;
    let (width, height) = (drawn.size(0).width.0 as u32, drawn.size(0).height.0 as u32);
    let bytes = drawn.as_bytes(0).ok_or("this drawing has no pixels")?;
    let back = parts_of(tones.back);
    let mut out = RgbImage::new(width, height);
    // (Blue, green, red, alpha, as GPUI draws them.)
    for (pixel, drawn) in out.pixels_mut().zip(bytes.as_chunks::<4>().0) {
        let clear = 1. - f32::from(drawn[3]) / 255.;
        *pixel = Rgb([2, 1, 0].map(|part: usize| (f32::from(drawn[part]) * (1. - clear) + back[2 - part] * 255. * clear) as u8));
    }
    Ok(out)
}

/// The drawing made to cover a screen: whatever size it says, it is drawn at ours, and what is
/// outside is cut away. (GPUI draws one at twice its size.)
fn covering(drawing: &str) -> Result<String, String> {
    let start = drawing.find("<svg").ok_or("this is no drawing")?;
    let end = start + drawing[start..].find('>').ok_or("this drawing's first line never ends")?;
    let tag = &drawing[start + 4..end];
    let given = |name: &str| attribute(tag, name).map(|(at, value)| (at, value.trim_end_matches("px").to_string()));
    let view = match (given("viewBox"), given("width"), given("height")) {
        (Some((_, view)), ..) => view,
        (None, Some((_, width)), Some((_, height))) if width.parse::<f32>().is_ok() && height.parse::<f32>().is_ok() => format!("0 0 {width} {height}"),
        _ => format!("0 0 {} {}", SIZE.0, SIZE.1),
    };
    let mut rest = tag.to_string();
    for name in ["viewBox", "width", "height", "preserveAspectRatio"] {
        if let Some((at, _)) = attribute(&rest, name) {
            rest.replace_range(at, "");
        }
    }
    let ours = format!("<svg viewBox=\"{view}\" width=\"{}\" height=\"{}\" preserveAspectRatio=\"xMidYMid slice\"{rest}", SIZE.0 / 2, SIZE.1 / 2);
    Ok(format!("{}{ours}{}", &drawing[..start], &drawing[end..]))
}

/// Where a tag's attribute is written, and its value.
fn attribute<'a>(tag: &'a str, name: &str) -> Option<(std::ops::Range<usize>, &'a str)> {
    let at = tag.match_indices(name).map(|(at, _)| at).find(|at| tag[..*at].ends_with(char::is_whitespace) && tag[at + name.len()..].trim_start().starts_with('='))?;
    let equals = at + tag[at..].find('=')?;
    let opens = equals + tag[equals..].find(['"', '\''])?;
    let quote = tag[opens..].chars().next()?;
    let closes = opens + 1 + tag[opens + 1..].find(quote)?;
    Some((at..closes + 1, &tag[opens + 1..closes]))
}

// ── Those drawn here ─────────────────────────────────────────────────────

/// A colour's red, green and blue, from 0 to 1.
type Parts = [f32; 3];

fn parts_of(colour: dry_core::Rgba) -> Parts {
    let colour = Colour::from(crate::bridge::hsla(colour));
    [colour.r, colour.g, colour.b]
}

fn mix(from: Parts, to: Parts, much: f32) -> Parts {
    std::array::from_fn(|part| from[part] + (to[part] - from[part]) * much.clamp(0., 1.))
}

/// The accent some way round the circle of hues: a neighbour of it, never a colour from elsewhere.
fn beside(accent: dry_core::Rgba, turn: f32) -> Parts {
    let colour = crate::bridge::hsla(accent);
    let colour = Colour::from(Hsla { h: (colour.h + turn).rem_euclid(1.), ..colour });
    [colour.r, colour.g, colour.b]
}

/// How bright a spot is this far from its middle: 1 there, and soft to nothing.
fn glow(x: f32, y: f32, (middle_x, middle_y): (f32, f32), wide: f32) -> f32 {
    let far = ((x - middle_x) * 1.6).powi(2) + (y - middle_y).powi(2);
    (-far / (wide * wide)).exp()
}

/// The wallpaper `name` at this size.
pub fn painted(name: &str, tones: Tones, (width, height): (u32, u32)) -> RgbImage {
    let back = parts_of(tones.back);
    let near = [beside(tones.accent, 0.), beside(tones.accent, 0.09), beside(tones.accent, -0.1)];
    // Every measure is of the picture's height, so a small one is the large one seen from afar.
    let size = height as f32;
    let at = |across: u32, down: u32| {
        let (x, y) = (across as f32 / width as f32, down as f32 / size);
        let colour = match name {
            "dawn" => dawn(back, &near, x, y),
            "hills" => hills(back, &near, x, y, size),
            "aurora" => aurora(back, &near, x, y),
            _ => dots(back, &near, x * width as f32 / size, y),
        };
        // A grain too fine to see, without which a slow change of colour shows as bands.
        let grain = (across.wrapping_mul(7919) ^ down.wrapping_mul(104_729)).wrapping_mul(2_654_435_761) >> 24;
        colour.map(|part| (part * 255. + grain as f32 / 255.).clamp(0., 255.) as u8)
    };
    let row = |down: usize, row: &mut [u8]| {
        for (across, pixel) in row.as_chunks_mut::<3>().0.iter_mut().enumerate() {
            *pixel = at(across as u32, down as u32);
        }
    };
    let mut picture = RgbImage::new(width, height);
    in_rows(&mut picture, width as usize * 3, &row);
    picture
}

/// Each row of `picture` painted, `wide` bytes long: by every processor at once, since a large one is
/// millions of pixels and none asks for another.
fn in_rows(picture: &mut [u8], wide: usize, row: &(impl Fn(usize, &mut [u8]) + Sync)) {
    let painters = if cfg!(target_family = "wasm") { 1 } else { std::thread::available_parallelism().map_or(1, usize::from) };
    let rows = (picture.len() / wide).div_ceil(painters);
    let paint = |first: usize, part: &mut [u8]| part.chunks_exact_mut(wide).enumerate().for_each(|(at, bytes)| row(first + at, bytes));
    if painters == 1 || picture.len() < SMALL {
        return paint(0, picture);
    }
    std::thread::scope(|threads| {
        for (at, part) in picture.chunks_mut(rows * wide).enumerate() {
            threads.spawn(move || paint(at * rows, part));
        }
    });
}

/// A picture of fewer bytes is painted sooner than threads are begun for it.
const SMALL: usize = 100_000;

fn dawn(back: Parts, near: &[Parts; 3], x: f32, y: f32) -> Parts {
    let sky = mix(back, near[0], 0.10 + 0.34 * y * y);
    let sky = mix(sky, near[2], 0.40 * glow(x, y, (0.72, 1.02), 0.62));
    mix(sky, [1., 0.96, 0.88], 0.30 * glow(x, y, (0.72, 1.0), 0.26))
}

fn aurora(back: Parts, near: &[Parts; 3], x: f32, y: f32) -> Parts {
    let bent = y + 0.10 * (x * 5.2).sin() + 0.05 * (x * 11. + 1.3).sin();
    let one = mix(back, near[0], 0.46 * glow(x, bent, (0.16, 0.22), 0.44));
    let two = mix(one, near[1], 0.42 * glow(x, bent, (0.82, 0.38), 0.46));
    mix(two, near[2], 0.36 * glow(x, bent, (0.46, 1.02), 0.42))
}

/// Ridges, the far ones pale and the near ones deep, each softened over the pixel it ends in.
fn hills(back: Parts, near: &[Parts; 3], x: f32, y: f32, size: f32) -> Parts {
    let sky = mix(mix(back, near[0], 0.05 + 0.12 * y), near[2], 0.22 * glow(x, y, (0.3, 0.5), 0.34));
    (0..5).fold(sky, |behind, ridge| {
        let ridge = ridge as f32;
        let (long, turn) = (2.1 + ridge * 1.15, ridge * 2.4);
        let top = 0.50 + ridge * 0.105 + 0.052 * (x * long + turn).sin() + 0.022 * (x * long * 2.7 + turn * 1.7).sin();
        let ground = mix(back, near[0], 0.15 + 0.10 * ridge);
        // Paler at its foot, where mist lies before the next one.
        let ground = mix(ground, back, 0.35 * ((y - top) * 4.).clamp(0., 1.));
        mix(behind, ground, (y - top) * size)
    })
}

fn dots(back: Parts, near: &[Parts; 3], x: f32, y: f32) -> Parts {
    const APART: f32 = 1. / 34.;
    let ground = mix(back, near[0], 0.04 + 0.08 * y);
    let off = |at: f32| (at / APART).fract() - 0.5;
    let far = (off(x).powi(2) + off(y).powi(2)).sqrt();
    // Each a little larger further down, so the pattern has a direction.
    mix(ground, near[0], 0.42 * ((0.07 + 0.07 * y - far) * 14.).clamp(0., 1.))
}

/// A drawn one as small as a button's picture, for the person to pick from.
pub fn small(name: &str, tones: Tones) -> Arc<gpui::RenderImage> {
    crate::background::drawable(DynamicImage::ImageRgb8(painted(name, tones, (192, 120))).into_rgba8())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(target_family = "wasm")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    const DAY: Tones = Tones { back: dry_core::Rgba(0xF1F4F7FF), accent: dry_core::Rgba(0x0A84FFFF) };
    const NIGHT: Tones = Tones { back: dry_core::Rgba(0x0B0B0DFF), accent: dry_core::Rgba(0x0A84FFFF) };

    fn sides(bytes: &[u8]) -> (u32, u32) {
        ImageReader::new(Cursor::new(bytes)).with_guessed_format().unwrap().into_dimensions().unwrap()
    }

    fn lightness(picture: &RgbImage) -> f32 {
        let all: f32 = picture.pixels().map(|pixel| pixel.0.iter().map(|part| f32::from(*part)).sum::<f32>()).sum();
        all / (picture.width() * picture.height() * 3) as f32
    }

    /// Words over it stay readable: it is about as light as the theme's back.
    #[test]
    fn each_drawn_one_is_light_by_day_and_dark_by_night() {
        for name in DRAWN {
            let (day, night) = (painted(name, DAY, (96, 60)), painted(name, NIGHT, (96, 60)));
            assert!(lightness(&day) > 165. && lightness(&night) < 75., "{name}: {} {}", lightness(&day), lightness(&night));
            assert_ne!(day.get_pixel(0, 0), day.get_pixel(48, 59), "{name} is one flat colour");
        }
    }

    #[test]
    fn a_drawing_covers_the_screen_whatever_size_it_says() {
        for drawing in ["<svg viewBox='0 0 40 20'><rect width='40' height='20' fill='#ff0000'/></svg>", "<svg width=\"40px\" height=\"20\"><rect width='40' height='20' fill='#ff0000'/></svg>"] {
            let picture = from_drawing(drawing, DAY).unwrap();
            assert_eq!(picture.dimensions(), SIZE);
            for at in [(0, 0), (1919, 1199), (960, 600)] {
                assert_eq!(picture.get_pixel(at.0, at.1).0, [255, 0, 0], "{drawing} at {at:?}");
            }
        }
        // Where it draws nothing, the theme's own back shows.
        assert_eq!(from_drawing("<svg viewBox='0 0 9 9'></svg>", DAY).unwrap().get_pixel(5, 5).0, [0xF1, 0xF4, 0xF7]);
        assert!(made("<svg><image href='/etc/hosts'/></svg>", DAY).unwrap_err().contains("another picture inside it"));
    }

    #[test]
    fn what_is_too_large_to_keep_is_made_smaller_and_the_rest_is_kept_as_it_is() {
        // Noise, which no format makes small.
        let mut seed = 1_u32;
        let noise = RgbImage::from_fn(2400, 1000, |_, _| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            Rgb([(seed >> 24) as u8, (seed >> 16) as u8, (seed >> 8) as u8])
        });
        let mut large = Cursor::new(Vec::new());
        noise.write_to(&mut large, image::ImageFormat::Png).unwrap();
        let kept = fitted(large.get_ref()).unwrap();
        assert!(kept.len() as u64 <= MOST_PICTURE_BYTES);
        assert_eq!(sides(&kept), (1920, 800));
        let mut little = Cursor::new(Vec::new());
        RgbImage::new(3, 2).write_to(&mut little, image::ImageFormat::Png).unwrap();
        assert_eq!(&fitted(little.get_ref()).unwrap(), little.get_ref());
        assert!(fitted(b"hello").is_err());
    }

    #[test]
    fn what_is_no_wallpaper_is_told_which_there_are() {
        assert_eq!(made("beach", DAY).unwrap_err(), "`beach` is no wallpaper: name one of dawn, hills, aurora, dots, or give a drawing as <svg …>, or a picture as data:image/jpeg;base64,…");
        assert_eq!(sides(&made("dots", NIGHT).unwrap()), SIZE);
    }
}
