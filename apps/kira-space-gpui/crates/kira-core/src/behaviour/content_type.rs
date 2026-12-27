//! The Content-Type a file name suggests; the web's table. A miss is visible in the field.

#[must_use]
pub fn content_type_for(name: &str) -> &'static str {
    const OTHER: &str = "application/octet-stream";
    let Some((_, extension)) = name.rsplit_once('.') else {
        return OTHER;
    };
    match extension.to_ascii_lowercase().as_str() {
        "txt" | "ts" => "text/plain",
        "md" => "text/markdown",
        "csv" => "text/csv",
        "htm" | "html" => "text/html",
        "css" => "text/css",
        "js" => "text/javascript",
        "json" => "application/json",
        "xml" => "application/xml",
        "yaml" | "yml" => "application/yaml",
        "pdf" => "application/pdf",
        "zip" => "application/zip",
        "gz" => "application/gzip",
        "tar" => "application/x-tar",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "webp" => "image/webp",
        "mp4" => "video/mp4",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        _ => OTHER,
    }
}
