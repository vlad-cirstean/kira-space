//! The bearer token of a request.

use hyper::header::{AUTHORIZATION, HeaderMap};

/// No `Debug` and no `Display`: the token reaches no log.
pub struct Bearer<'a>(&'a str);

impl<'a> Bearer<'a> {
    /// The value after `Bearer ` of the first `Authorization` header.
    pub fn of(headers: &'a HeaderMap) -> Option<Self> {
        headers
            .get(AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.strip_prefix("Bearer "))
            .map(Self)
    }

    /// The token, for a check in constant time.
    pub fn expose(&self) -> &'a str {
        self.0
    }
}
