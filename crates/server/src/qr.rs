//! The QR picture of an invite link, as squares the app draws itself: no
//! image is made.
//!
//! ```text
//!   squares("https://192.168.1.20:8443/#pair=…")  ──►  (29, [true, false, …])
//!                                                       width, then 29 × 29 squares,
//!                                                       row by row; true = dark
//! ```

use qrcode::{Color, QrCode};

/// The width of the picture in squares, and every square row by row (top
/// row first, left to right), `true` for a dark one. The quiet border a
/// reader needs around the picture is not included: the app draws it.
pub fn squares(link: &str) -> Result<(usize, Vec<bool>), String> {
    let code = QrCode::new(link).map_err(|problem| format!("The link does not fit in a QR picture: {problem}"))?;
    let dark: Vec<bool> = code.to_colors().into_iter().map(|color| color == Color::Dark).collect();
    Ok((code.width(), dark))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_invite_link_makes_a_square_picture() {
        let (width, dark) = squares("https://192.168.1.20:8443/#pair=ABC234&pin=AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8").unwrap();
        assert_eq!(dark.len(), width * width);
        // Every QR picture has a dark finder square in its top left corner.
        assert!(dark[0]);
        assert!(dark.iter().any(|square| !square));
    }

    #[test]
    fn too_long_a_link_is_a_sentence() {
        let problem = squares(&"x".repeat(8000)).unwrap_err();
        assert!(problem.starts_with("The link does not fit"), "{problem}");
    }
}
