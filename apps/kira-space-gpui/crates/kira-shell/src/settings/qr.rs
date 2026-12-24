//! A QR code of the app's own URL, painted as dark modules on a light square.

use gpui::{
    Bounds, IntoElement, ParentElement as _, Styled as _, canvas, div, fill, point, px, size,
};
use kira_ui::mark::mark;
use kira_ui::tokens::{QR_INK, QR_PAPER};
use qrcode::{Color, EcLevel, QrCode};

/// Side of the square, and the light margin around the code, in modules.
const SIDE: f32 = 144.0;
const BORDER: usize = 2;

pub(super) fn qr(url: &str, label: String) -> Option<impl IntoElement> {
    let code = QrCode::with_error_correction_level(url, EcLevel::M).ok()?;
    let width = code.width();
    let modules = code.to_colors();
    let paint = canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            window.paint_quad(fill(bounds, QR_PAPER.hsla()));
            let cell = bounds.size.width / (width + 2 * BORDER) as f32;
            for (at, _) in modules
                .iter()
                .enumerate()
                .filter(|(_, module)| **module == Color::Dark)
            {
                let origin = bounds.origin
                    + point(
                        cell * (at % width + BORDER) as f32,
                        cell * (at / width + BORDER) as f32,
                    );
                let square = Bounds::new(origin, size(cell, cell));
                window.paint_quad(fill(square, QR_INK.hsla()));
            }
        },
    )
    .size(px(SIDE))
    .flex_none();
    let code = div().child(mark("mobile-access-qr-code", paint));
    Some(mark("mobile-access-qr", code).image(label))
}
