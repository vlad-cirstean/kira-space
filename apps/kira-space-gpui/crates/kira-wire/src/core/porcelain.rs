use std::borrow::Cow;

use serde::{Deserialize, Serialize};

use crate::Json;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct BlameLine {
    pub sha: String,
    pub author: String,
    #[serde(rename = "authorTimeSeconds")]
    pub author_time_seconds: i64,
    pub summary: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct DiffLineKind(pub Cow<'static, str>);

impl DiffLineKind {
    pub const CONTEXT: Self = Self(Cow::Borrowed("context"));
    pub const ADD: Self = Self(Cow::Borrowed("add"));
    pub const DEL: Self = Self(Cow::Borrowed("del"));
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct DiffLine {
    pub kind: DiffLineKind,
    pub text: String,
    #[serde(rename = "oldLine", default, skip_serializing_if = "Option::is_none")]
    pub old_line: Option<i64>,
    #[serde(rename = "newLine", default, skip_serializing_if = "Option::is_none")]
    pub new_line: Option<i64>,
    #[serde(rename = "noNewlineAtEof")]
    pub no_newline_at_eof: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct DiffHunk {
    #[serde(rename = "oldStart")]
    pub old_start: i64,
    #[serde(rename = "oldLines")]
    pub old_lines: i64,
    #[serde(rename = "newStart")]
    pub new_start: i64,
    #[serde(rename = "newLines")]
    pub new_lines: i64,
    pub heading: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub lines: Vec<DiffLine>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct FileDiffBodyKind(pub Cow<'static, str>);

impl FileDiffBodyKind {
    pub const TEXT: Self = Self(Cow::Borrowed("text"));
    pub const BINARY: Self = Self(Cow::Borrowed("binary"));
    pub const LFS_POINTER: Self = Self(Cow::Borrowed("lfsPointer"));
    pub const TOO_LARGE: Self = Self(Cow::Borrowed("tooLarge"));
    pub const EMPTY: Self = Self(Cow::Borrowed("empty"));
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct FileDiffBody {
    pub kind: FileDiffBodyKind,
    #[serde(
        default,
        deserialize_with = "crate::null_default",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub hunks: Vec<DiffHunk>,
    #[serde(rename = "oldBytes", default, skip_serializing_if = "Option::is_none")]
    pub old_bytes: Option<i64>,
    #[serde(rename = "newBytes", default, skip_serializing_if = "Option::is_none")]
    pub new_bytes: Option<i64>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub oid: String,
    #[serde(default, skip_serializing_if = "crate::is_zero")]
    pub bytes: i64,
    #[serde(rename = "limitBytes", default, skip_serializing_if = "crate::is_zero")]
    pub limit_bytes: i64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reason: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct FileChangeKind(pub Cow<'static, str>);

impl FileChangeKind {
    pub const ADDED: Self = Self(Cow::Borrowed("added"));
    pub const MODIFIED: Self = Self(Cow::Borrowed("modified"));
    pub const DELETED: Self = Self(Cow::Borrowed("deleted"));
    pub const RENAMED: Self = Self(Cow::Borrowed("renamed"));
    pub const COPIED: Self = Self(Cow::Borrowed("copied"));
    pub const TYPE_CHANGED: Self = Self(Cow::Borrowed("typeChanged"));
    pub const UNMERGED: Self = Self(Cow::Borrowed("unmerged"));
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct FileChange {
    pub kind: FileChangeKind,
    pub path: String,
    #[serde(
        rename = "originalPath",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub original_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub similarity: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct TagAnnotation {
    pub tagger: String,
    pub date: i64,
    pub subject: String,
    pub body: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct RefRow {
    pub refname: String,
    pub kind: String,
    #[serde(rename = "shortName")]
    pub short_name: String,
    #[serde(rename = "objectId")]
    pub object_id: String,
    #[serde(
        rename = "peeledObjectId",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub peeled_object_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream: Option<String>,
    #[serde(default, skip_serializing_if = "serde_json::Value::is_null")]
    pub track: Json,
    #[serde(rename = "committerDate")]
    pub committer_date: i64,
    #[serde(rename = "isHead")]
    pub is_head: bool,
    #[serde(
        rename = "checkedOutIn",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub checked_out_in: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub annotation: Option<TagAnnotation>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct CommitSignature {
    pub status: String,
    pub signer: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct CommitTrailer {
    pub token: String,
    pub value: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct CommitIdentity {
    pub name: String,
    pub email: String,
    pub timestamp: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct DecorationRefKind(pub Cow<'static, str>);

impl DecorationRefKind {
    pub const BRANCH: Self = Self(Cow::Borrowed("branch"));
    pub const REMOTE_BRANCH: Self = Self(Cow::Borrowed("remoteBranch"));
    pub const TAG: Self = Self(Cow::Borrowed("tag"));
    pub const HEAD: Self = Self(Cow::Borrowed("head"));
    pub const STASH: Self = Self(Cow::Borrowed("stash"));
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct DecorationRef {
    pub kind: DecorationRefKind,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(rename = "isHead")]
    pub is_head: bool,
    pub index: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct CommitDetail {
    pub sha: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub parents: Vec<String>,
    pub author: CommitIdentity,
    pub committer: CommitIdentity,
    pub subject: String,
    pub body: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub trailers: Vec<CommitTrailer>,
    pub signature: CommitSignature,
    #[serde(deserialize_with = "crate::null_default")]
    pub decoration: Vec<DecorationRef>,
    #[serde(rename = "parentIndex")]
    pub parent_index: i64,
    #[serde(deserialize_with = "crate::null_default")]
    pub files: Vec<FileChange>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct StashEntry {
    pub index: i64,
    pub sha: String,
    #[serde(rename = "baseSha")]
    pub base_sha: String,
    #[serde(rename = "baseSubject")]
    pub base_subject: String,
    #[serde(rename = "indexSha")]
    pub index_sha: String,
    #[serde(
        rename = "untrackedSha",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub untracked_sha: Option<String>,
    pub message: String,
    #[serde(deserialize_with = "crate::required")]
    pub branch: Option<String>,
    pub timestamp: i64,
    #[serde(rename = "fileCount")]
    pub file_count: i64,
    #[serde(rename = "includedUntracked")]
    pub included_untracked: bool,
}
