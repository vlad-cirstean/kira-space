//! The colour a request method is named in, wherever one shows.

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
