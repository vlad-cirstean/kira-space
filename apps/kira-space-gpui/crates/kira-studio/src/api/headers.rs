use kira_wire::model::SavedHeader;

/// The value of the last `Content-Type` row, as the backend would send it.
pub fn explicit_content_type(headers: &[SavedHeader]) -> Option<&str> {
    headers
        .iter()
        .rfind(|h| h.name.trim().eq_ignore_ascii_case("content-type"))
        .map(|h| h.value.as_str())
}
