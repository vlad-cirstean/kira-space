//! The colour a request method is named in, wherever one shows.

use gpui::SharedString;
use kira_ui::controls::{Badge, BadgeVariant, badge};
use kira_ui::tokens::{Colour, colours};

pub fn method_colour(method: &str) -> Colour {
    match method {
        "GET" => colours::METHOD_GET,
        "POST" => colours::METHOD_POST,
        "PUT" => colours::METHOD_PUT,
        "PATCH" => colours::METHOD_PATCH,
        "DELETE" => colours::METHOD_DELETE,
        "HEAD" => colours::METHOD_HEAD,
        "OPTIONS" => colours::METHOD_OPTIONS,
        _ => colours::FG_SUBTLE,
    }
}

/// A method named in its own colour, so no screen passes the colour itself.
pub fn method_badge(testid: impl Into<SharedString>, method: impl Into<SharedString>) -> Badge {
    let method = method.into();
    badge(testid)
        .variant(BadgeVariant::Chip)
        .ink(method_colour(&method).hsla())
        .data_font(true)
        .label(method)
}
