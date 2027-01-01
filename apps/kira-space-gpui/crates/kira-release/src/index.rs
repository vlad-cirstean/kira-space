//! The release index spares `install.sh` and the app the GitHub REST API.

use std::collections::HashSet;
use std::fmt::Write;

use crate::consts::{INDEX_HEADER, MAX_INDEX_BYTES};
use crate::version::release_version;
use crate::{Asset, Release};

fn is_digest(text: &str) -> bool {
    text.strip_prefix("sha256:").is_some_and(|hex| {
        hex.len() == 64 && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    })
}

/// Every candidate needs a sha256 digest on `asset`; one without fails the build rather than
/// vanishing from the list. `publish` names a draft listed although still a draft.
pub fn format_index(releases: &[Release], asset: &str, publish: &str) -> Result<String, String> {
    let mut rows = Vec::new();
    let mut seen = HashSet::new();
    for release in releases {
        let Some(version) = release_version(&release.tag) else {
            continue;
        };
        let pending = release.tag == publish
            && release.draft
            && !release.prerelease
            && release.has_asset(asset);
        if !pending && !release.eligible(asset) {
            continue;
        }
        let tag = release.tag.as_str();
        if !seen.insert(tag) {
            return Err(format!("duplicate release {tag}"));
        }
        let found = release
            .assets
            .iter()
            .find(|a| a.name == asset && a.state == "uploaded" && a.size > 0);
        if let Some(found) = found {
            if !is_digest(&found.digest) {
                return Err(format!(
                    "release {tag}: asset {asset} has no sha256 digest (got {:?})",
                    found.digest
                ));
            }
            rows.push((version, tag, found));
        }
    }
    if !publish.is_empty() && !seen.contains(publish) {
        return Err(format!(
            "release {publish} to publish not found as an eligible draft or release"
        ));
    }
    if rows.is_empty() {
        return Err("no eligible release".into());
    }
    rows.sort_by(|a, b| a.0.cmp(&b.0));
    let mut text = format!("{INDEX_HEADER}\n");
    for (_, tag, found) in rows {
        // Writing to a String cannot fail.
        let _ignored = writeln!(text, "{tag} {asset} {} {}", found.size, found.digest);
    }
    Ok(text)
}

/// The strict inverse of [`format_index`]: one malformed line refuses the file, so a damaged index
/// never drives an install.
pub fn parse_index(data: &[u8]) -> Result<Vec<Release>, String> {
    if data.len() > MAX_INDEX_BYTES {
        return Err(format!("release index larger than {MAX_INDEX_BYTES} bytes"));
    }
    let text = std::str::from_utf8(data).map_err(|_| "release index: not UTF-8".to_owned())?;
    let mut lines = text.lines();
    if lines.next() != Some(INDEX_HEADER) {
        return Err("release index: missing or unknown header".into());
    }
    let mut releases = Vec::new();
    let mut seen = HashSet::new();
    for (line, number) in lines.zip(2..) {
        let fields: Vec<&str> = line.split(' ').collect();
        let &[tag, name, size, digest] = fields.as_slice() else {
            return Err(format!(
                "release index line {number}: want 4 fields, got {}",
                fields.len()
            ));
        };
        let bad = |what: &str| format!("release index line {number}: {what}");
        if release_version(tag).is_none() {
            return Err(bad(&format!("bad tag {tag:?}")));
        }
        if name.is_empty() {
            return Err(bad("empty asset name"));
        }
        let size = match size.parse::<i64>() {
            Ok(n) if size.starts_with(|c| matches!(c, '1'..='9')) => n,
            _ => return Err(bad(&format!("bad size {size:?}"))),
        };
        if !is_digest(digest) {
            return Err(bad("bad digest"));
        }
        if !seen.insert(tag) {
            return Err(bad(&format!("duplicate tag {tag}")));
        }
        releases.push(Release {
            tag: tag.to_owned(),
            assets: vec![Asset {
                name: name.to_owned(),
                state: "uploaded".to_owned(),
                size,
                digest: digest.to_owned(),
                ..Asset::default()
            }],
            ..Release::default()
        });
    }
    if releases.is_empty() {
        return Err("release index: no releases".into());
    }
    Ok(releases)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ASSET: &str = "app.dmg";

    fn zero() -> String {
        format!("sha256:{}", "0".repeat(64))
    }

    fn release(tag: &str, size: i64, digest: &str) -> Release {
        Release {
            tag: tag.into(),
            assets: vec![Asset {
                name: ASSET.into(),
                state: "uploaded".into(),
                size,
                digest: digest.into(),
                ..Asset::default()
            }],
            ..Release::default()
        }
    }

    #[test]
    fn format_index_filters_sorts_and_refuses() {
        let good = |tag: &str| release(tag, 10, &zero());
        let draft = Release {
            draft: true,
            ..good("v0.3.2")
        };
        let pre = Release {
            prerelease: true,
            ..good("v0.3.3")
        };
        let no_asset = Release {
            tag: "v0.3.4".into(),
            ..Release::default()
        };
        let pre_draft = Release {
            prerelease: true,
            ..draft.clone()
        };
        let all = vec![
            good("v0.3.10"),
            draft.clone(),
            pre.clone(),
            no_asset,
            release("v0.3.5", 0, &zero()),
            good("v0.3.6-rc.1"),
            good("v0.3.9"),
        ];
        type Case<'a> = (&'a str, Vec<Release>, &'a str, Result<&'a str, &'a str>);
        let cases: Vec<Case> = vec![
            ("filters and sorts", all, "", Ok("v0.3.9 v0.3.10")),
            (
                "publish draft included",
                vec![good("v0.3.1"), draft.clone()],
                "v0.3.2",
                Ok("v0.3.1 v0.3.2"),
            ),
            (
                "draft without publish excluded",
                vec![good("v0.3.1"), draft],
                "",
                Ok("v0.3.1"),
            ),
            (
                "publish prerelease draft rejected",
                vec![good("v0.3.1"), pre_draft],
                "v0.3.2",
                Err("not found"),
            ),
            (
                "missing digest",
                vec![good("v0.3.1"), release("v0.3.7", 10, "")],
                "",
                Err("v0.3.7"),
            ),
            (
                "duplicate",
                vec![good("v0.3.1"), good("v0.3.1")],
                "",
                Err("duplicate"),
            ),
            (
                "unknown publish",
                vec![good("v0.3.1")],
                "v0.3.9",
                Err("not found"),
            ),
            ("empty", vec![pre], "", Err("no eligible")),
        ];
        for (name, releases, publish, want) in cases {
            let got = format_index(&releases, ASSET, publish);
            match want {
                Err(part) => assert!(got.unwrap_err().contains(part), "{name}"),
                Ok(tags) => {
                    let got = got.unwrap();
                    assert!(
                        got.starts_with(INDEX_HEADER) && got.ends_with('\n'),
                        "{name}"
                    );
                    let listed: Vec<&str> = got
                        .lines()
                        .skip(1)
                        .filter_map(|l| l.split(' ').next())
                        .collect();
                    assert_eq!(listed.join(" "), tags, "{name}");
                }
            }
        }
    }

    #[test]
    fn parse_index_refuses_any_bad_line() {
        let zero = zero();
        let line = format!("v0.3.3 app.dmg 10 {zero}");
        let h = format!("{INDEX_HEADER}\n");
        let sized = |size: &str| format!("{h}v0.3.3 app.dmg {size} {zero}\n");
        let rejects = [
            ("no header", format!("{line}\n")),
            ("other header", format!("# kira-release-index 2\n{line}\n")),
            ("empty", String::new()),
            ("header only", h.clone()),
            ("three fields", format!("{h}v0.3.3 app.dmg 10\n")),
            ("five fields", format!("{h}{line} x\n")),
            ("double space", format!("{h}v0.3.3  app.dmg 10 {zero}\n")),
            ("suffix tag", format!("{h}v0.3.3-rc.1 app.dmg 10 {zero}\n")),
            ("no v tag", format!("{h}0.3.3 app.dmg 10 {zero}\n")),
            ("zero size", sized("0")),
            ("leading zero size", sized("010")),
            ("signed size", sized("+10")),
            ("overflow size", sized("99999999999999999999")),
            ("short digest", format!("{h}v0.3.3 app.dmg 10 sha256:00\n")),
            (
                "upper digest",
                format!("{h}v0.3.3 app.dmg 10 sha256:{}\n", "A".repeat(64)),
            ),
            (
                "other algo",
                format!("{h}v0.3.3 app.dmg 10 sha512:{}\n", "0".repeat(64)),
            ),
            ("duplicate", format!("{h}{line}\n{line}\n")),
            ("blank line", format!("{h}{line}\n\n")),
            ("too big", format!("{h}{}\n", "#".repeat(MAX_INDEX_BYTES))),
        ];
        for (name, text) in rejects {
            assert!(parse_index(text.as_bytes()).is_err(), "{name}");
        }
    }

    #[test]
    fn a_formatted_index_parses_back() {
        let releases = [
            release("v0.3.10", 12, &zero()),
            release("v0.3.9", 11, &zero()),
        ];
        let text = format_index(&releases, ASSET, "").unwrap();
        let got = parse_index(text.as_bytes()).unwrap();
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].tag, "v0.3.9");
        assert_eq!(got[1].assets[0].size, 12);
        assert!(got[1].has_asset(ASSET));
    }
}
