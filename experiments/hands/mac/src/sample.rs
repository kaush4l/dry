//! sample.rs: the small window the hands are tried on: a form that remembers what was done to it.

use std::cell::RefCell;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{NSAccessibility, NSButton, NSControl, NSScrollView, NSSecureTextField, NSSlider, NSTextField, NSTextView, NSView, NSWindow};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

use crate::mark;

/// What happened to it, for a test to read.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Told {
    pub name: String,
    pub password: String,
    pub slider: f64,
    pub scrolled: f64,
    /// Each button that was pressed, and what the name field held then.
    pub pressed: Vec<(String, String)>,
}

pub struct Sample {
    pub window: Retained<NSWindow>,
    name: Retained<NSTextField>,
    password: Retained<NSSecureTextField>,
    slider: Retained<NSSlider>,
    notes: Retained<NSScrollView>,
    presses: Retained<Presses>,
}

struct Kept {
    name: Retained<NSTextField>,
    pressed: RefCell<Vec<(String, String)>>,
}

define_class!(
    // SAFETY: NSObject asks nothing of a subclass, and this one has no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Kept]
    struct Presses;

    unsafe impl NSObjectProtocol for Presses {}

    impl Presses {
        #[unsafe(method(pressed:))]
        fn pressed(&self, button: &NSButton) {
            // The words still being typed count, as they would for a person.
            let held = self.ivars().name.currentEditor().map_or_else(|| self.ivars().name.stringValue(), |editor| editor.string());
            self.ivars().pressed.borrow_mut().push((button.title().to_string(), held.to_string()));
        }
    }
);

/// Where things lie: another place, size and order for each number, so ten tries are ten windows.
struct Layout {
    window: NSRect,
    left: f64,
    name_y: f64,
    password_y: f64,
    buttons_y: f64,
    buttons: [&'static str; 3],
}

fn layout(number: usize) -> Layout {
    let part = |of: usize, by: f64| (number * 7 % of) as f64 * by;
    let is_flipped = number % 2 == 1;
    let orders = [["Save", "Cancel", "Delete"], ["Cancel", "Save", "Delete"], ["Delete", "Cancel", "Save"], ["Cancel", "Delete", "Save"]];
    Layout {
        window: NSRect::new(NSPoint::new(60.0 + part(5, 90.0), 60.0 + part(3, 70.0)), NSSize::new(420.0 + part(4, 60.0), 360.0 + part(3, 40.0))),
        left: 20.0 + part(6, 12.0),
        name_y: if is_flipped { 250.0 } else { 300.0 },
        password_y: if is_flipped { 300.0 } else { 250.0 },
        buttons_y: 20.0 + part(4, 8.0),
        buttons: orders[number % orders.len()],
    }
}

impl Sample {
    /// It is put behind every other window and never takes the keyboard, so nobody is disturbed.
    pub fn open(main: MainThreadMarker, number: usize) -> Self {
        let layout = layout(number);
        let window = mark::window(main, "Sample form", layout.window);
        let view = window.contentView().expect("a titled window has a content view");
        let at = |x: f64, y: f64, width: f64, height: f64| NSRect::new(NSPoint::new(x, y), NSSize::new(width, height));
        let label = |words: &str, y: f64| {
            let label = NSTextField::labelWithString(&NSString::from_str(words), main);
            label.setFrame(at(layout.left, y + 2.0, 80.0, 18.0));
            view.addSubview(&label);
        };
        label("Name", layout.name_y);
        label("Password", layout.password_y);
        label("Size", 210.0);
        let name = NSTextField::initWithFrame(NSTextField::alloc(main), at(layout.left + 84.0, layout.name_y, 220.0, 24.0));
        name.setAccessibilityLabel(Some(&NSString::from_str("Name")));
        let password = NSSecureTextField::initWithFrame(NSSecureTextField::alloc(main), at(layout.left + 84.0, layout.password_y, 220.0, 24.0));
        password.setAccessibilityLabel(Some(&NSString::from_str("Password")));
        let slider = NSSlider::initWithFrame(NSSlider::alloc(main), at(layout.left + 84.0, 208.0, 220.0, 24.0));
        slider.setMaxValue(100.0);
        slider.setAccessibilityLabel(Some(&NSString::from_str("Size")));
        let notes = NSTextView::scrollableTextView(main);
        notes.setFrame(at(layout.left, layout.buttons_y + 50.0, 304.0, 90.0));
        if let Some(text) = notes.documentView().and_then(|view| view.downcast::<NSTextView>().ok()) {
            let lines: String = (1..=40).map(|line| format!("Line {line} of the notes\n")).collect();
            text.setString(&NSString::from_str(&lines));
            text.setEditable(false);
        }
        for part in [&**name as &NSView, &password, &slider, &notes] {
            view.addSubview(part);
        }
        // SAFETY: NSObject's plain init.
        let presses: Retained<Presses> =
            unsafe { msg_send![super(Presses::alloc(main).set_ivars(Kept { name: name.clone(), pressed: RefCell::default() })), init] };
        for (place, title) in layout.buttons.iter().enumerate() {
            let target: &AnyObject = presses.as_ref();
            // SAFETY: `Sample` keeps the target as long as the window, and it answers `pressed:`.
            let button = unsafe { NSButton::buttonWithTitle_target_action(&NSString::from_str(title), Some(target), Some(sel!(pressed:)), main) };
            button.setFrame(at(layout.left + place as f64 * 102.0, layout.buttons_y, 96.0, 30.0));
            view.addSubview(&button);
        }
        window.orderBack(None);
        Sample { window, name, password, slider, notes, presses }
    }

    pub fn told(&self) -> Told {
        let words = |field: &NSControl| field.currentEditor().map_or_else(|| field.stringValue(), |editor| editor.string()).to_string();
        Told {
            name: words(&self.name),
            password: words(&self.password),
            slider: self.slider.doubleValue(),
            scrolled: self.notes.contentView().bounds().origin.y,
            pressed: self.presses.ivars().pressed.borrow().clone(),
        }
    }
}
