//! The shared repository at one commit, as a value.

use std::collections::BTreeMap;

use kira_messages::messages::catalog::backend as catalog;
use kira_messages::text::backend::SpaceConfigSyncManifestTooLargeBody;
use kira_wire::configsync::Problem;

use crate::manifest;
use crate::modules::{MANIFEST_FILE, syncable_file};

pub const MAX_ENTRIES: usize = 5000;
pub const MAX_BLOB_BYTES: usize = kira_config::MAX_FILE_BYTES;

/// One regular file of a commit's listing; the lister leaves out links and folders.
#[derive(Clone, Debug)]
pub struct Blob {
    pub path: String,
    pub object: String,
}

#[derive(Clone, Debug)]
pub enum ReadError {
    TooLarge,
    /// The first line of git's own text.
    Failed(Problem),
}

/// `path` as the module and file it is synced as, when a listed module shares it.
pub fn module_file<'a>(path: &'a str, modules: &[String]) -> Option<(&'a str, &'a str)> {
    let (module, file) = path.split_once('/')?;
    let listed = !file.contains('/') && modules.iter().any(|m| m == module);
    (listed && syncable_file(module, file)).then_some((module, file))
}

/// The content of one shared commit that its manifest lists.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SharedTree {
    pub commit: String,
    pub modules: Vec<String>,
    pub files: BTreeMap<String, BTreeMap<String, Vec<u8>>>,
}

impl SharedTree {
    pub fn file(&self, module: &str, name: &str) -> Option<&[u8]> {
        self.files.get(module)?.get(name).map(Vec::as_slice)
    }

    /// `entries` counts the whole listing, folders and links included.
    pub fn read(
        commit: &str,
        entries: usize,
        blobs: &[Blob],
        mut read: impl FnMut(&str) -> Result<Vec<u8>, ReadError>,
    ) -> Result<Self, Problem> {
        if entries > MAX_ENTRIES {
            return Err(manifest::problem(
                catalog::SPACE_CONFIG_SYNC_MANIFEST_TOO_MANY_BODY.text(),
            ));
        }
        let mut content = |object: &str, name: &str| match read(object) {
            Ok(data) if data.len() <= MAX_BLOB_BYTES => Ok(data),
            Ok(_) | Err(ReadError::TooLarge) => {
                let message = SpaceConfigSyncManifestTooLargeBody { file: &name };
                Err(manifest::problem(&message.to_string()))
            }
            Err(ReadError::Failed(problem)) => Err(problem),
        };
        let listed = blobs
            .iter()
            .find(|blob| blob.path == MANIFEST_FILE)
            .ok_or_else(|| {
                manifest::problem(catalog::SPACE_CONFIG_SYNC_MANIFEST_MISSING_BODY.text())
            })?;
        let modules = manifest::parse(&content(&listed.object, MANIFEST_FILE)?)?;
        let mut files: BTreeMap<String, BTreeMap<String, Vec<u8>>> = BTreeMap::new();
        for blob in blobs {
            let Some((module, file)) = module_file(&blob.path, &modules) else {
                continue;
            };
            let data = content(&blob.object, &blob.path)?;
            files
                .entry(module.to_owned())
                .or_default()
                .insert(file.to_owned(), data);
        }
        Ok(Self {
            commit: commit.to_owned(),
            modules,
            files,
        })
    }
}
