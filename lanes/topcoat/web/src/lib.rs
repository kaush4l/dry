//! The page's own Rust: dry's pets and terminal screen (`dry_core`), built for the browser.
//!
//! Plain functions over the module's memory, no generated glue: the page (`page.js`) writes text
//! into memory got from `alloc`, calls a function, and reads what it gave back from `out_ptr` and
//! `out_len`. Handles are small numbers; 0 is none.
//!
//!   pet_new(name, theme, variation)     ──► handle      a shipped pet, coloured by a shipped theme
//!   pet_frame(handle, t, what it sees)  ──► JSON        {next, colours, draws}
//!   term_new(cols, rows)                ──► handle      a screen, as the Mac app's terminal keeps it
//!   term_write(handle, bytes)                           what the machine's shell wrote
//!   term_view(handle)                   ──► JSON        {lines, cursor}, and replies in `term_replies`
//!   term_key(handle, name)              ──► bytes       a key, as the program expects it

use std::cell::RefCell;
use std::sync::Arc;

use dry_core::pet::{Alive, Inputs, Pet, Pointer, shipped};
use dry_core::terminal::{Screen, keys};
use dry_core::{Rgba, Setting, Theme};

thread_local! {
    static OUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static PETS: RefCell<Vec<Option<Living>>> = const { RefCell::new(Vec::new()) };
    static SCREENS: RefCell<Vec<Option<Screen>>> = const { RefCell::new(Vec::new()) };
}

struct Living {
    pet: Arc<Pet>,
    alive: Option<Alive>,
    theme: Theme,
    variation: usize,
}

/// Room for `len` bytes the page is about to write. Taken back by the function it is given to.
#[unsafe(no_mangle)]
pub extern "C" fn alloc(len: usize) -> *mut u8 {
    let mut bytes = Vec::<u8>::with_capacity(len.max(1));
    let at = bytes.as_mut_ptr();
    std::mem::forget(bytes);
    at
}

#[unsafe(no_mangle)]
pub extern "C" fn out_ptr() -> *const u8 {
    OUT.with(|out| out.borrow().as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn out_len() -> usize {
    OUT.with(|out| out.borrow().len())
}

/// The bytes the page wrote at `at`, taken back.
fn taken(at: *mut u8, len: usize) -> Vec<u8> {
    // Safety: `at` came from `alloc(len)` and the page wrote `len` bytes there.
    unsafe { Vec::from_raw_parts(at, len, len.max(1)) }
}

fn text(at: *mut u8, len: usize) -> String {
    String::from_utf8_lossy(&taken(at, len)).into_owned()
}

fn give(bytes: Vec<u8>) -> usize {
    let len = bytes.len();
    OUT.with(|out| *out.borrow_mut() = bytes);
    len
}

/// Keeps `thing` in `list`, giving back its handle (place + 1).
fn keep<T>(list: &mut Vec<Option<T>>, thing: T) -> u32 {
    let at = list.iter().position(Option::is_none).unwrap_or_else(|| {
        list.push(None);
        list.len() - 1
    });
    list[at] = Some(thing);
    at as u32 + 1
}

// -- Pets --

/// The shipped pet `name` in the shipped theme `theme` (its name, as the theme file gives it)
/// and its variation `variation` ("light", "dark", or one of its own). 0 when there is no such pet.
#[unsafe(no_mangle)]
pub extern "C" fn pet_new(name: *mut u8, name_len: usize, theme: *mut u8, theme_len: usize, variation: *mut u8, variation_len: usize) -> u32 {
    let (name, theme, variation) = (text(name, name_len), text(theme, theme_len), text(variation, variation_len));
    let Some(pet) = shipped(&name).and_then(|file| Pet::read(&name, file).ok()) else { return 0 };
    let theme = Theme::built_in().into_iter().find(|t| t.name == theme).unwrap_or_else(Theme::default_theme);
    let variation = theme.variation(&variation).unwrap_or(0);
    PETS.with(|pets| keep(&mut pets.borrow_mut(), Living { pet: Arc::new(pet), alive: None, theme, variation }))
}

#[unsafe(no_mangle)]
pub extern "C" fn pet_drop(handle: u32) {
    PETS.with(|pets| pets.borrow_mut().get_mut(handle as usize - 1).map(Option::take));
}

/// How tall a lane the pet needs at the bottom of the window, in px; -1 for one that lives
/// behind the page.
#[unsafe(no_mangle)]
pub extern "C" fn pet_lane(handle: u32) -> f32 {
    PETS.with(|pets| pets.borrow()[handle as usize - 1].as_ref().and_then(|l| l.pet.lane()).unwrap_or(-1.0))
}

/// The pet lives up to `t` seconds, seeing what it is given, and gives its picture as JSON:
/// `{"next": seconds or null, "colours": ["#RRGGBBAA"], "draws": [x, y, w, h, ink, alpha, ...]}`.
#[allow(clippy::too_many_arguments)]
#[unsafe(no_mangle)]
pub extern "C" fn pet_frame(handle: u32, t: f64, width: f32, height: f32, still: bool, hour: f64, seen: bool, x: f32, y: f32, clicks: u32, inside: bool) -> usize {
    let pointer = seen.then_some(Pointer { x, y, clicks, inside });
    let sees = Inputs { width, height, still, hour, pointer };
    let json = PETS.with(|pets| {
        let mut pets = pets.borrow_mut();
        let living = pets[handle as usize - 1].as_mut().expect("a living pet");
        let alive = living.alive.get_or_insert_with(|| Alive::new(living.pet.clone(), sees, t));
        alive.see(sees, t);
        let frame = alive.frame(t);
        let colour = |token: dry_core::ColourToken| match living.theme.value(token.0, living.variation).setting {
            Setting::Colour(rgba) => rgba,
            _ => Rgba(0),
        };
        let colours: Vec<String> = frame.colours.iter().map(|mix| format!("\"{}\"", mix.colour(colour).to_text())).collect();
        let mut draws = String::new();
        for d in &frame.draws {
            if !draws.is_empty() {
                draws.push(',');
            }
            draws.push_str(&format!("{},{},{},{},{},{}", d.x, d.y, d.w, d.h, d.ink, d.alpha));
        }
        let next = frame.next.map_or("null".to_string(), |n| n.to_string());
        format!("{{\"next\":{next},\"colours\":[{}],\"draws\":[{draws}]}}", colours.join(","))
    });
    give(json.into_bytes())
}

// -- Terminal screens --

#[unsafe(no_mangle)]
pub extern "C" fn term_new(columns: usize, lines: usize) -> u32 {
    SCREENS.with(|screens| keep(&mut screens.borrow_mut(), Screen::new(columns, lines)))
}

#[unsafe(no_mangle)]
pub extern "C" fn term_drop(handle: u32) {
    SCREENS.with(|screens| screens.borrow_mut().get_mut(handle as usize - 1).map(Option::take));
}

fn with_screen<R>(handle: u32, work: impl FnOnce(&mut Screen) -> R) -> R {
    SCREENS.with(|screens| work(screens.borrow_mut()[handle as usize - 1].as_mut().expect("a screen")))
}

/// What the program wrote.
#[unsafe(no_mangle)]
pub extern "C" fn term_write(handle: u32, at: *mut u8, len: usize) {
    let bytes = taken(at, len);
    with_screen(handle, |screen| screen.write(&bytes));
}

#[unsafe(no_mangle)]
pub extern "C" fn term_resize(handle: u32, columns: usize, lines: usize) {
    with_screen(handle, |screen| screen.resize(columns, lines));
}

/// The screen as JSON: `{"lines": ["..."], "cursor": [column, line, shown]}`.
#[unsafe(no_mangle)]
pub extern "C" fn term_view(handle: u32) -> usize {
    let json = with_screen(handle, |screen| {
        let lines: Vec<String> = (0..screen.lines()).map(|line| json_string(&screen.line_text(line))).collect();
        let cursor = screen.cursor();
        screen.mark_drawn();
        format!("{{\"lines\":[{}],\"cursor\":[{},{},{}]}}", lines.join(","), cursor.column, cursor.line, cursor.shown)
    });
    give(json.into_bytes())
}

/// Bytes the screen owes the program (answers to its questions, such as where the cursor is).
#[unsafe(no_mangle)]
pub extern "C" fn term_replies(handle: u32) -> usize {
    give(with_screen(handle, Screen::take_replies))
}

/// The bytes for a key by its name (`enter`, `ctrl-c`, `a`), as the screen's modes want them.
#[unsafe(no_mangle)]
pub extern "C" fn term_key(handle: u32, at: *mut u8, len: usize) -> usize {
    let name = text(at, len);
    let bytes = match keys::named(&name) {
        Some((key, held)) => with_screen(handle, |screen| keys::bytes(key, held, &screen.modes())),
        None => Vec::new(),
    };
    give(bytes)
}

/// Pasted text, as bytes, marked when the program asked for that.
#[unsafe(no_mangle)]
pub extern "C" fn term_paste(handle: u32, at: *mut u8, len: usize) -> usize {
    let pasted = text(at, len);
    give(with_screen(handle, |screen| keys::paste(&pasted, screen.modes().bracketed_paste)))
}

fn json_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
