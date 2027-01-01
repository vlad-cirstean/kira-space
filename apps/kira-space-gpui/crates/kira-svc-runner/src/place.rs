//! Which host a terminal or run id belongs to.

use std::collections::HashMap;

use crate::rows::LOCAL_HOST_ID;

/// The hosts picked before a launch. An id never placed is local.
#[derive(Default)]
pub struct Places {
    placed: HashMap<String, String>,
}

impl Places {
    /// Names the host of `id`'s next launch; the local host, or none, clears it.
    pub fn place(&mut self, id: &str, host: &str) {
        if host.is_empty() || host == LOCAL_HOST_ID {
            self.placed.remove(id);
        } else {
            self.placed.insert(id.to_owned(), host.to_owned());
        }
    }

    /// The placement, else the host of the stored row, which an earlier life of the app wrote,
    /// else the local one.
    pub fn host_of<'a>(&'a self, id: &str, row_host: Option<&'a str>) -> &'a str {
        let placed = self.placed.get(id).map(String::as_str);
        placed
            .or(row_host.filter(|host| !host.is_empty()))
            .unwrap_or(LOCAL_HOST_ID)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placement_beats_the_row_which_beats_local() {
        let mut places = Places::default();
        assert_eq!(places.host_of("t", None), LOCAL_HOST_ID);
        assert_eq!(places.host_of("t", Some("box")), "box");
        places.place("t", "other");
        assert_eq!(places.host_of("t", Some("box")), "other");
        places.place("t", LOCAL_HOST_ID);
        assert_eq!(places.host_of("t", None), LOCAL_HOST_ID);
    }
}
