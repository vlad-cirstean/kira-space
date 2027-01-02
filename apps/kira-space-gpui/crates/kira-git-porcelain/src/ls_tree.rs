//! The listing of one commit's files.

use bstr::{BString, ByteSlice as _};

use crate::records::RecordSplitter;
use crate::{Args, Result, args, invalid};

const SYMLINK_MODE: &[u8] = b"120000";

/// Every file of `commit`, folders walked into, NUL delimited.
pub fn ls_tree_args(commit: &str) -> Args {
    let mut out = args(["ls-tree", "-r", "-z", "--full-tree"]);
    out.push(commit.into());
    out
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeBlob {
    pub path: BString,
    pub object: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listing {
    /// Every record, links and submodules included, for a caller's cap.
    pub entries: usize,
    /// The regular files: no link, no submodule.
    pub blobs: Vec<TreeBlob>,
}

pub fn parse_ls_tree(raw: &[u8]) -> Result<Listing> {
    let records = RecordSplitter::split_all(raw, 0, "ls-tree")?;
    let mut listing = Listing {
        entries: records.len(),
        blobs: Vec::new(),
    };
    for record in records {
        let Some((meta, path)) = record.split_once_str("\t") else {
            return Err(invalid!(
                "porcelain: ls-tree: a record without a path: {:?}",
                record.as_bstr()
            ));
        };
        let mut fields = meta.fields();
        let (Some(mode), Some(kind), Some(object), None) =
            (fields.next(), fields.next(), fields.next(), fields.next())
        else {
            return Err(invalid!(
                "porcelain: ls-tree: unexpected fields: {:?}",
                meta.as_bstr()
            ));
        };
        if kind != b"blob" || mode == SYMLINK_MODE {
            continue;
        }
        listing.blobs.push(TreeBlob {
            path: path.into(),
            object: String::from_utf8_lossy(object).into_owned(),
        });
    }
    Ok(listing)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_regular_files_are_listed_and_every_record_is_counted() {
        let raw = b"100644 blob a1\tkira-config.yaml\0120000 blob b2\tagent/link\0\
            160000 commit c3\tvendor/dep\0100755 blob d4\tagent/with\ttab\0";
        let listing = parse_ls_tree(raw).unwrap();
        assert_eq!(listing.entries, 4);
        let files: Vec<_> = listing
            .blobs
            .iter()
            .map(|blob| (blob.path.to_str_lossy(), blob.object.as_str()))
            .collect();
        assert_eq!(
            files,
            [
                ("kira-config.yaml".into(), "a1"),
                ("agent/with\ttab".into(), "d4"),
            ]
        );
        assert_eq!(parse_ls_tree(b"").unwrap(), Listing::default());
        assert!(parse_ls_tree(b"100644 blob a1\tcut").is_err());
    }
}
