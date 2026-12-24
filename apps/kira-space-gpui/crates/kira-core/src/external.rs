//! Links that leave the app.

use gpui::App;
use kira_backend::Call;
use kira_i18n::messages::catalog::common;
use kira_wire::bridge::{LINK_SERVICE_OPEN_EXTERNAL, LinkOpenExternalArgs};

use crate::announce::announce;
use crate::log;
use crate::text::t;

/// True for an `http` or `https` URL, the only kind that leaves the app.
pub fn is_web_url(url: &str) -> bool {
    url.split_once("://").is_some_and(|(scheme, rest)| {
        !rest.is_empty()
            && (scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https"))
    })
}

/// Opens `url` in the system's browser. The backend refuses anything but http and https too.
pub fn call(url: &str, cx: &App) -> Call<()> {
    let args = LinkOpenExternalArgs {
        url: url.to_owned(),
    };
    kira_query::client::call(LINK_SERVICE_OPEN_EXTERNAL, (args,), cx)
}

/// Opens `url` and logs a failure. `false` when `url` is not a web link and nothing was sent.
pub fn open_url(url: &str, cx: &App) -> bool {
    if !is_web_url(url) {
        log::warn(
            "openExternal",
            "refused a link that is not http or https",
            None,
        );
        return false;
    }
    let call = call(url, cx);
    log::fire(call, "openExternal", "cannot open the link", cx);
    true
}

/// Opens `url`; a failure is also announced.
pub fn open_announced(url: &str, cx: &mut App) {
    let call = call(url, cx);
    cx.spawn(async move |cx| {
        if let Err(error) = call.wait().await {
            log::warn("openExternal", "cannot open the link", Some(&error));
            cx.update(|cx| {
                let said = t(cx, common::ERROR_OPEN_LINK_ANNOUNCE, &[]);
                announce(said, cx);
            });
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::is_web_url;

    #[test]
    fn only_web_links_leave_the_app() {
        assert!(is_web_url("https://example.com/a?b=1"));
        assert!(is_web_url("HTTP://example.com"));
        for url in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "https://",
            "example.com",
            "",
        ] {
            assert!(!is_web_url(url), "{url}");
        }
    }
}
