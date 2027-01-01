//! The image of a host as up to three cached layers: base, the user's setup script, the host user.
//! Each is tagged by a hash of its inputs, so a changed input rebuilds its layer and those above.
//! Tags are the same bytes the app has always made: images on a user's machine stay valid.

use std::ffi::OsString;
use std::path::Path;

use kira_base::digest::sha256_hex;

use crate::record::{self, IMAGE_CUSTOM, ImageSpec, Refusal};

const REPO_DEV: &str = "kira-dev";
const REPO_SETUP: &str = "kira-host-setup";
const REPO_HOST: &str = "kira-host";

const KIRA_DEV: &str = include_str!("images/kira-dev.Dockerfile");
const USER: &str = include_str!("images/user.Dockerfile");
const EXAMPLE: &str = include_str!("images/example.Dockerfile");

pub const DOCKERFILE: &str = "Dockerfile";
const SETUP_SCRIPT: &str = "setup.sh";

/// One file of a layer's build context.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContextFile {
    pub name: &'static str,
    pub content: String,
}

/// Where a layer comes from when its tag is missing here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    Pull,
    Build(Vec<ContextFile>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layer {
    /// `base`, `setup` or `user`.
    pub name: &'static str,
    pub reference: String,
    pub source: Source,
}

impl Layer {
    /// The build log's line for a layer whose tag is there already. A pulled one has none.
    pub fn present_line(&self) -> Option<String> {
        match self.source {
            Source::Pull => None,
            Source::Build(_) => Some(format!("== {}: {} cached\n", self.name, self.reference)),
        }
    }

    /// The build log's line before the layer is pulled or built.
    pub fn making_line(&self) -> String {
        let verb = match self.source {
            Source::Pull => "pulling",
            Source::Build(_) => "building",
        };
        format!("== {}: {verb} {}\n", self.name, self.reference)
    }
}

/// The first 12 hex digits over `len:part` of each input.
fn short_hash(parts: &[&str]) -> String {
    let joined: String = parts
        .iter()
        .map(|part| format!("{}:{part}", part.len()))
        .collect();
    let mut hash = sha256_hex(joined.as_bytes());
    hash.truncate(12);
    hash
}

/// The tag of the shipped base image; it changes with the Dockerfile text.
pub fn kira_dev_ref() -> String {
    format!("{REPO_DEV}:{}", short_hash(&[KIRA_DEV]))
}

/// The text Settings shows for extending kira-dev with `FROM`.
pub fn example_dockerfile() -> String {
    let reference = kira_dev_ref();
    let tag = reference.rsplit_once(':').map_or("", |(_, tag)| tag);
    EXAMPLE.replace("@TAG@", tag)
}

fn dockerfile(content: String) -> ContextFile {
    ContextFile {
        name: DOCKERFILE,
        content,
    }
}

/// The layers of `spec`, lowest first. The last one is what the container runs.
pub fn plan(spec: &ImageSpec) -> Result<Vec<Layer>, Refusal> {
    record::check_image(spec)?;
    let base = if spec.kind == IMAGE_CUSTOM {
        Layer {
            name: "base",
            reference: spec.base.clone(),
            source: Source::Pull,
        }
    } else {
        Layer {
            name: "base",
            reference: kira_dev_ref(),
            source: Source::Build(vec![dockerfile(KIRA_DEV.to_owned())]),
        }
    };
    let mut below = base.reference.clone();
    let mut layers = vec![base];
    if !spec.setup_script.trim().is_empty() {
        let text = format!(
            "FROM {below}\nUSER root\nCOPY setup.sh /tmp/kira-setup.sh\nRUN sh -e /tmp/kira-setup.sh && rm -f /tmp/kira-setup.sh\n"
        );
        let reference = format!("{REPO_SETUP}:{}", short_hash(&[&below, &spec.setup_script]));
        below.clone_from(&reference);
        layers.push(Layer {
            name: "setup",
            reference,
            source: Source::Build(vec![
                dockerfile(text),
                ContextFile {
                    name: SETUP_SCRIPT,
                    content: spec.setup_script.clone(),
                },
            ]),
        });
    }
    layers.push(Layer {
        name: "user",
        reference: format!("{REPO_HOST}:{}", short_hash(&[&below, USER])),
        source: Source::Build(vec![dockerfile(USER.replace("@BASE@", &below))]),
    });
    Ok(layers)
}

/// Docker CLI arguments that succeed when `reference` is here.
pub fn inspect_args(reference: &str) -> Vec<OsString> {
    ["image", "inspect", "--format", "{{.Id}}", reference]
        .map(OsString::from)
        .to_vec()
}

/// Whether the error output of [`inspect_args`] says the image is not here, as opposed to any
/// other failure.
pub fn inspect_says_missing(stderr: &str) -> bool {
    stderr.contains("No such image")
}

pub fn pull_args(reference: &str) -> Vec<OsString> {
    ["pull", reference].map(OsString::from).to_vec()
}

/// `docker build` of the context in `dir`, tagged `reference`.
pub fn build_args(dir: &Path, reference: &str) -> Vec<OsString> {
    let mut args: Vec<OsString> = ["build", "--progress=plain", "--tag", reference, "--file"]
        .map(OsString::from)
        .to_vec();
    args.extend([dir.join(DOCKERFILE).into(), dir.into()]);
    args
}
