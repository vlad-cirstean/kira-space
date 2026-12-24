//! The list filter: a trimmed, case-blind "contains". An empty query matches everything.

pub struct Needle(String);

impl Needle {
    pub fn new(query: &str) -> Self {
        Self(query.trim().to_lowercase())
    }

    pub fn matches(&self, text: &str) -> bool {
        self.0.is_empty() || text.to_lowercase().contains(&self.0)
    }

    /// True when one of `fields` holds the query.
    pub fn any<'a>(&self, fields: impl IntoIterator<Item = &'a str>) -> bool {
        self.0.is_empty() || fields.into_iter().any(|field| self.matches(field))
    }
}

pub fn matches_query(text: &str, query: &str) -> bool {
    Needle::new(query).matches(text)
}
