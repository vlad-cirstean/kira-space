//! The engine's disk usage as table rows.

use kira_i18n::format;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::docker;
use kira_wire::docker::{DiskCategory, DiskUsage, VolumeDisk};

const VOLUME_LIMIT: usize = 10;

pub struct DiskRow<'a> {
    pub key: &'static str,
    pub label: Message,
    pub category: &'a DiskCategory,
}

pub fn disk_rows(usage: &DiskUsage) -> [DiskRow<'_>; 4] {
    let row = |key, label, category| DiskRow {
        key,
        label,
        category,
    };
    [
        row("images", docker::SECTION_IMAGES_LABEL, &usage.images),
        row(
            "containers",
            docker::SECTION_CONTAINERS_LABEL,
            &usage.containers,
        ),
        row("volumes", docker::SECTION_VOLUMES_LABEL, &usage.volumes),
        row(
            "build-cache",
            docker::DISK_BUILD_CACHE_LABEL,
            &usage.build_cache,
        ),
    ]
}

pub struct VolumeSizes<'a> {
    /// The largest first, as the engine reports them.
    pub shown: &'a [VolumeDisk],
    pub more: usize,
}

pub fn volume_sizes(usage: &DiskUsage) -> VolumeSizes<'_> {
    let all = &usage.volume_sizes;
    VolumeSizes {
        shown: &all[..all.len().min(VOLUME_LIMIT)],
        more: all.len().saturating_sub(VOLUME_LIMIT),
    }
}

/// A negative size is one the engine did not measure.
pub fn disk_size_text(size: i64) -> String {
    if size < 0 {
        format::display_value(None)
    } else {
        format::bytes(size as f64)
    }
}
