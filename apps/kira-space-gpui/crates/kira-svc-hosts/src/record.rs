//! A host the user set up, and the checks of the fields they edit. Local is implicit: no record.

use std::fmt;

pub use kira_wire::hosts::ImageSpec;

/// The only host kind so far.
pub const KIND_DOCKER: &str = "docker";
/// The image built from Kira's own Dockerfile.
pub const IMAGE_KIRA_DEV: &str = "kira-dev";
/// An image on top of a base the user names.
pub const IMAGE_CUSTOM: &str = "custom";

pub const MAX_NAME_CHARS: usize = 64;
pub const MAX_SCRIPT_BYTES: usize = 64 << 10;

/// One Docker host: one container, many repositories and tasks.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Host {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub image: ImageSpec,
    /// Commits a new repository is seeded with; `None` is the whole history.
    pub seed_depth: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Name,
    Kind,
    SeedDepth,
    ImageKind,
    BaseMissing,
    BaseSet,
    ScriptSize,
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Name => "hosts: name must be 1 to 64 characters",
            Self::Kind => "hosts: unknown host kind",
            Self::SeedDepth => "hosts: seed depth must be positive",
            Self::ImageKind => "hosts: unknown image kind",
            Self::BaseMissing => "hosts: custom image needs a base",
            Self::BaseSet => "hosts: kira-dev image takes no base",
            Self::ScriptSize => "hosts: setup script is over 64 KiB",
        })
    }
}

impl std::error::Error for Refusal {}

/// The fields a user edits; the first refusal wins.
pub fn check(host: &Host) -> Result<(), Refusal> {
    if host.name.trim().is_empty() || host.name.chars().count() > MAX_NAME_CHARS {
        return Err(Refusal::Name);
    }
    if host.kind != KIND_DOCKER {
        return Err(Refusal::Kind);
    }
    if host.seed_depth.is_some_and(|depth| depth < 1) {
        return Err(Refusal::SeedDepth);
    }
    check_image(&host.image)
}

/// An image spec on its own, so Settings can ask before a host exists.
pub fn check_image(spec: &ImageSpec) -> Result<(), Refusal> {
    match spec.kind.as_str() {
        IMAGE_KIRA_DEV if !spec.base.is_empty() => return Err(Refusal::BaseSet),
        IMAGE_CUSTOM if spec.base.trim().is_empty() => return Err(Refusal::BaseMissing),
        IMAGE_KIRA_DEV | IMAGE_CUSTOM => {}
        _ => return Err(Refusal::ImageKind),
    }
    if spec.setup_script.len() > MAX_SCRIPT_BYTES {
        return Err(Refusal::ScriptSize);
    }
    Ok(())
}
