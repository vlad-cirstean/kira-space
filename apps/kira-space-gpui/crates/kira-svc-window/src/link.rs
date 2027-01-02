//! `LinkService`: opens a web address in the browser. Only the shape is checked: the text comes
//! from commit messages and terminal output.

use std::sync::Arc;

use kira_messages::messages::catalog::backend::CORE_LINK_INVALID_URL_BODY;
use kira_service::{Ctx, Registry, Service, ServiceError, codes};
use kira_wire::bridge::LINK_SERVICE_OPEN_EXTERNAL;
use kira_wire::hostcall::UrlArgs;

/// `http` or `https` with a host, as written: the URL parser alone would read `https:host` and
/// `https:///host` as having one.
fn web_address(raw: &str) -> bool {
    let Some((scheme, rest)) = raw.split_once("://") else {
        return false;
    };
    let web = scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https");
    web && !rest.starts_with(['/', '\\']) && url::Url::parse(raw).is_ok_and(|u| u.has_host())
}

#[derive(Default)]
pub struct LinkService;

impl LinkService {
    async fn open_external(&self, ctx: &Ctx, url: String) -> Result<(), ServiceError> {
        if !web_address(&url) {
            let text = CORE_LINK_INVALID_URL_BODY.text();
            return Err(ServiceError::text(codes::BAD_REQUEST, text));
        }
        let args = UrlArgs { url };
        ctx.host()
            .call("browser.openUrl", move |host| host.browser_open_url(args))
            .await?;
        Ok(())
    }
}

impl Service for LinkService {
    fn name(&self) -> &'static str {
        "link"
    }

    fn register(self: Arc<Self>, to: &mut Registry) {
        to.method(
            LINK_SERVICE_OPEN_EXTERNAL,
            |service: Arc<Self>, ctx, (args,)| async move {
                service.open_external(&ctx, args.url).await
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::web_address;

    #[test]
    fn only_web_addresses_with_a_host_open() {
        for ok in ["https://example.com/docs?q=1", "HTTP://localhost:3000/"] {
            assert!(web_address(ok), "{ok}");
        }
        for refused in [
            "javascript:alert(1)",
            "file:///etc/passwd",
            "ftp://example.com/x",
            "https://",
            "https:example.com",
            "https:///example.com",
            "//example.com",
            "example.com",
            "",
        ] {
            assert!(!web_address(refused), "{refused}");
        }
    }
}
