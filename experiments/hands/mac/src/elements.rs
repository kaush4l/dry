//! elements.rs: what is in a window, read through the accessibility API: what a screen reader reads.

use std::ptr::{NonNull, null};

use hands::{Element, Rect};
use objc2_application_services::{AXError, AXUIElement, AXValue, AXValueType};
use objc2_core_foundation::{CFArray, CFBoolean, CFNumber, CFRetained, CFString, CFType, CGPoint, CGSize};

/// More than this is a page nobody reads whole; the rest is left out, and the window says so.
const MOST: usize = 300;
const DEEPEST: usize = 40;

/// A window's title and its elements, numbered from 1.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Window {
    pub title: String,
    pub elements: Vec<Element>,
}

/// The window of an app at this place: the one whose picture was taken, so the two always agree.
/// Another app is read only with the Accessibility permission; without it macOS answers with an error.
pub fn window_at(pid: i32, at: Rect) -> Result<Window, String> {
    // SAFETY: plain calls with live objects.
    let app = unsafe { AXUIElement::new_application(pid) };
    // An app that hangs must not hang this one.
    unsafe { app.set_messaging_timeout(3.0) };
    attribute(&app, "AXWindows")?;
    let is_there = |window: &CFRetained<AXUIElement>| place(window).is_some_and(|place| is_near(place, at));
    let window = many(&app, "AXWindows").into_iter().find(is_there).ok_or("the window in the picture is not among those that can be read: look again")?;
    let mut elements = Vec::new();
    walk(&window, &mut elements, 0);
    Ok(Window { title: words(&window, "AXTitle"), elements })
}

fn is_near(a: Rect, b: Rect) -> bool {
    [(a.x, b.x), (a.y, b.y), (a.width, b.width), (a.height, b.height)].iter().all(|(a, b)| (a - b).abs() < 2.0)
}

fn walk(from: &AXUIElement, found: &mut Vec<Element>, depth: usize) {
    if depth > DEEPEST {
        return;
    }
    for child in many(from, "AXChildren") {
        if found.len() >= MOST {
            return;
        }
        if let Some(element) = read(&child, found.len() + 1) {
            found.push(element);
        }
        walk(&child, found, depth + 1);
    }
}

/// None for what only holds others, or has no place on the screen.
fn read(from: &AXUIElement, number: usize) -> Option<Element> {
    let is_secret = words(from, "AXSubrole") == "AXSecureTextField";
    let role = match words(from, "AXRole").as_str() {
        "AXButton" => "button",
        "AXTextField" if is_secret => "password field",
        "AXTextField" | "AXComboBox" => "text field",
        "AXTextArea" => "text area",
        "AXCheckBox" => "check box",
        "AXRadioButton" => "choice",
        "AXPopUpButton" | "AXMenuButton" => "menu",
        "AXSlider" => "slider",
        "AXLink" => "link",
        "AXStaticText" => "words",
        "AXImage" => "picture",
        "AXRow" => "row",
        "AXTab" => "tab",
        _ => return None,
    };
    let at = place(from).filter(|at| at.width > 0.0 && at.height > 0.0)?;
    let names = ["AXTitle", "AXDescription", "AXPlaceholderValue", "AXHelp"];
    let name = names.iter().map(|name| words(from, name)).find(|name| !name.is_empty()).unwrap_or_default();
    let value = if is_secret { String::new() } else { words(from, "AXValue") };
    let is_focused = attribute(from, "AXFocused").ok().and_then(|yes| yes.downcast::<CFBoolean>().ok()).is_some_and(|yes| yes.as_bool());
    Some(Element { number, role: role.into(), name, value, at, is_secret, is_focused })
}

/// Which element has the cursor now, asked again right before a key is sent: is it a password's?
pub fn is_secret_focused(pid: i32) -> Result<bool, String> {
    // SAFETY: as above.
    let app = unsafe { AXUIElement::new_application(pid) };
    let focused = one(&app, "AXFocusedUIElement")?;
    Ok(words(&focused, "AXSubrole") == "AXSecureTextField")
}

fn attribute(from: &AXUIElement, name: &str) -> Result<CFRetained<CFType>, String> {
    let mut found: *const CFType = null();
    // SAFETY: a live element, a name, and a place for the answer, which is ours to free ("copy").
    unsafe {
        let came = from.copy_attribute_value(&CFString::from_str(name), NonNull::from(&mut found));
        match (came, NonNull::new(found.cast_mut())) {
            (AXError::Success, Some(found)) => Ok(CFRetained::from_raw(found)),
            (AXError::APIDisabled, _) => Err("macOS has not allowed this app to read other apps (System Settings, Privacy & Security, Accessibility)".into()),
            (problem, _) => Err(format!("{name} could not be read (error {})", problem.0)),
        }
    }
}

fn one(from: &AXUIElement, name: &str) -> Result<CFRetained<AXUIElement>, String> {
    attribute(from, name)?.downcast::<AXUIElement>().map_err(|_| format!("{name} is no element"))
}

fn many(from: &AXUIElement, name: &str) -> Vec<CFRetained<AXUIElement>> {
    let Ok(list) = attribute(from, name).and_then(|list| list.downcast::<CFArray>().map_err(|_| "no list".to_string())) else { return Vec::new() };
    // SAFETY: a list of the system's own objects, each checked below for what it is.
    let list: CFRetained<CFArray<CFType>> = unsafe { CFRetained::cast_unchecked(list) };
    list.iter().filter_map(|item| item.downcast::<AXUIElement>().ok()).collect()
}

/// Empty when there is none, or it is no text or number.
fn words(from: &AXUIElement, name: &str) -> String {
    let Ok(value) = attribute(from, name) else { return String::new() };
    if let Some(text) = value.downcast_ref::<CFString>() {
        return text.to_string();
    }
    value.downcast_ref::<CFNumber>().and_then(|number| number.as_f64()).map(|number| format!("{number:.2}")).unwrap_or_default()
}

fn place(of: &AXUIElement) -> Option<Rect> {
    let (mut at, mut size) = (CGPoint::ZERO, CGSize::ZERO);
    let (at_value, size_value) = (attribute(of, "AXPosition").ok()?, attribute(of, "AXSize").ok()?);
    let (at_value, size_value) = (at_value.downcast_ref::<AXValue>()?, size_value.downcast_ref::<AXValue>()?);
    // SAFETY: each is given a place of the kind it is asked for; a value of another kind says false.
    let is_read = unsafe {
        at_value.value(AXValueType::CGPoint, NonNull::from(&mut at).cast()) && size_value.value(AXValueType::CGSize, NonNull::from(&mut size).cast())
    };
    is_read.then_some(Rect { x: at.x, y: at.y, width: size.width, height: size.height })
}
