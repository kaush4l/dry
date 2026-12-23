//! place.rs: from a place in a picture to a place on the screen.
//!
//! ```text
//! picture: 760 × 520 pixels      screen: a window of 380 × 260 points at (100, 50)
//!   (304, 440)            ──►      100 + 304 × 380/760 = 252,  50 + 440 × 260/520 = 270
//! ```
//!
//! Whatever the display's scale and however the picture was shrunk, only these two sizes count.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

/// In points, from the top left of the main display.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    pub fn holds(&self, at: Point) -> bool {
        at.x >= self.x && at.y >= self.y && at.x < self.x + self.width && at.y < self.y + self.height
    }

    pub fn middle(&self) -> Point {
        Point { x: self.x + self.width / 2.0, y: self.y + self.height / 2.0 }
    }
}

/// A window on the screen, and the picture that was taken of it.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
pub struct Frame {
    pub window: Rect,
    /// The picture's size in pixels.
    pub width: f64,
    pub height: f64,
}

impl Frame {
    /// None when the place is outside the picture: a wrong guess must not land on another window.
    pub fn on_screen(&self, x: f64, y: f64) -> Option<Point> {
        let is_inside = x >= 0.0 && y >= 0.0 && x < self.width && y < self.height;
        is_inside.then(|| Point { x: self.window.x + x * self.window.width / self.width, y: self.window.y + y * self.window.height / self.height })
    }

    pub fn in_picture(&self, at: Point) -> Point {
        Point { x: (at.x - self.window.x) * self.width / self.window.width, y: (at.y - self.window.y) * self.height / self.window.height }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: Rect = Rect { x: 100.0, y: 50.0, width: 380.0, height: 260.0 };

    #[test]
    fn a_place_in_a_picture_is_the_same_place_on_the_screen_at_any_scale() {
        // The same button in the same window: on a sharp display, on a plain one, and shrunk.
        for (width, height, x, y) in [(760.0, 520.0, 304.0, 440.0), (380.0, 260.0, 152.0, 220.0), (190.0, 130.0, 76.0, 110.0)] {
            let frame = Frame { window: WINDOW, width, height };
            assert_eq!(frame.on_screen(x, y), Some(Point { x: 252.0, y: 270.0 }));
            assert_eq!(frame.in_picture(Point { x: 252.0, y: 270.0 }), Point { x, y });
        }
    }

    #[test]
    fn a_place_outside_the_picture_is_nowhere() {
        let frame = Frame { window: WINDOW, width: 760.0, height: 520.0 };
        for (x, y) in [(-1.0, 5.0), (760.0, 5.0), (5.0, 520.0), (f64::NAN, 5.0)] {
            assert_eq!(frame.on_screen(x, y), None);
        }
    }
}
