use kira_wire::model::SavedHeader;

/// The value of the last `Content-Type` row, as the backend would send it.
pub fn explicit_content_type(headers: &[SavedHeader]) -> Option<&str> {
    headers
        .iter()
        .rfind(|h| h.name.trim().eq_ignore_ascii_case("content-type"))
        .map(|h| h.value.as_str())
}

/// Request header names with the group each shows; response-only headers are left out.
pub const REQUEST_HEADERS: [(&str, &str); 8] = [
    (
        "content",
        "Content-Type Content-Length Content-Encoding Content-Language Content-Disposition \
         Content-Location Content-Range Content-MD5",
    ),
    (
        "negotiation",
        "Accept Accept-Encoding Accept-Language Accept-Charset Accept-Datetime Prefer",
    ),
    (
        "auth",
        "Authorization Proxy-Authorization Cookie X-Api-Key X-CSRF-Token",
    ),
    (
        "caching",
        "Cache-Control Pragma If-Match If-None-Match If-Modified-Since If-Unmodified-Since \
         If-Range ETag",
    ),
    (
        "connection",
        "Connection Keep-Alive Upgrade TE Transfer-Encoding Trailer Expect Host Via Max-Forwards",
    ),
    (
        "cors",
        "Origin Access-Control-Request-Method Access-Control-Request-Headers Sec-Fetch-Mode \
         Sec-Fetch-Site Sec-Fetch-Dest Sec-Fetch-User",
    ),
    ("client", "User-Agent Referer From Date DNT Range"),
    (
        "proxy/tracing",
        "Forwarded X-Forwarded-For X-Forwarded-Host X-Forwarded-Proto X-Request-ID \
         X-Correlation-ID X-Requested-With Idempotency-Key Link",
    ),
];

const CONTENT_TYPES: [&str; 11] = [
    "application/json",
    "application/x-www-form-urlencoded",
    "multipart/form-data",
    "text/plain",
    "text/html",
    "application/xml",
    "text/xml",
    "application/octet-stream",
    "application/graphql-response+json",
    "text/csv",
    "application/pdf",
];

/// What the value of header `name` offers; a value ending in a space is a prefix to type after.
pub fn value_completions(name: &str) -> Vec<&'static str> {
    let fixed: &[&str] = match name.trim().to_ascii_lowercase().as_str() {
        "content-type" => &CONTENT_TYPES,
        "accept" => {
            let mut all = CONTENT_TYPES.to_vec();
            all.extend(["*/*", "application/json, text/plain, */*"]);
            return all;
        }
        "accept-encoding" => &["gzip, deflate, br", "gzip", "identity"],
        "accept-language" => &["en-US,en;q=0.9", "*"],
        "cache-control" => &["no-cache", "no-store", "max-age=0", "must-revalidate"],
        "connection" => &["keep-alive", "close"],
        "content-encoding" => &["gzip", "deflate", "br"],
        "transfer-encoding" => &["chunked"],
        "x-requested-with" => &["XMLHttpRequest"],
        "authorization" => &["Bearer ", "Basic ", "Digest ", "Token ", "ApiKey "],
        "prefer" => &["return=representation", "return=minimal"],
        _ => &[],
    };
    fixed.to_vec()
}
