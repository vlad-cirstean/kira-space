//! Image, volume and network lists.

use std::cmp::Ordering;

use kira_i18n::collate::natural_cmp;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, docker};
use kira_wire::docker::{Image, Network, Volume};

use crate::matches_query;

/// Title and hint of an empty list.
pub type Listed = (Message, Option<Message>);

pub struct ImageRow<'a> {
    pub image: &'a Image,
    pub title: &'a str,
}

impl ImageRow<'_> {
    /// Tags beyond the title.
    pub fn more_tags(&self) -> usize {
        self.image.tags.len().saturating_sub(1)
    }
}

pub fn short_id(id: &str) -> String {
    id.strip_prefix("sha256:")
        .unwrap_or(id)
        .chars()
        .take(12)
        .collect()
}

fn by_name_then_key(a: (&str, &str), b: (&str, &str)) -> Ordering {
    natural_cmp(a.0, b.0).then_with(|| natural_cmp(a.1, b.1))
}

pub fn image_rows<'a>(images: &'a [Image], query: &str) -> Vec<ImageRow<'a>> {
    let mut out: Vec<ImageRow<'a>> = images
        .iter()
        .filter(|i| {
            matches_query(&i.id, query) || i.tags.iter().any(|tag| matches_query(tag, query))
        })
        .map(|image| ImageRow {
            image,
            title: image.tags.first().map_or("<none>", String::as_str),
        })
        .collect();
    out.sort_by(|a, b| by_name_then_key((a.title, &a.image.id), (b.title, &b.image.id)));
    out
}

pub fn volume_rows<'a>(volumes: &'a [Volume], query: &str) -> Vec<&'a Volume> {
    let mut out: Vec<&Volume> = volumes
        .iter()
        .filter(|v| matches_query(&v.name, query))
        .collect();
    out.sort_by(|a, b| natural_cmp(&a.name, &b.name));
    out
}

pub fn network_rows<'a>(networks: &'a [Network], query: &str) -> Vec<&'a Network> {
    let mut out: Vec<&Network> = networks
        .iter()
        .filter(|n| matches_query(&n.name, query))
        .collect();
    out.sort_by(|a, b| by_name_then_key((&a.name, &a.id), (&b.name, &b.id)));
    out
}

fn empty(query: &str, none: Listed, no_match: Option<Message>) -> Listed {
    if query.trim().is_empty() {
        none
    } else {
        (common::STATE_NO_MATCHES_EMPTY, no_match)
    }
}

pub fn image_empty(query: &str) -> Listed {
    empty(
        query,
        (
            docker::IMAGE_NONE_EMPTY,
            Some(docker::IMAGE_NONE_EMPTY_HINT),
        ),
        Some(docker::IMAGE_NO_MATCHES_EMPTY_HINT),
    )
}

pub fn volume_empty(query: &str) -> Listed {
    empty(
        query,
        (
            docker::VOLUME_NONE_EMPTY,
            Some(docker::VOLUME_NONE_EMPTY_HINT),
        ),
        Some(docker::VOLUME_NO_MATCHES_EMPTY_HINT),
    )
}

pub fn network_empty(query: &str) -> Listed {
    empty(
        query,
        (docker::NETWORK_NONE_EMPTY, None),
        Some(docker::NETWORK_NO_MATCHES_EMPTY_HINT),
    )
}
