//! Which releases to delete whole, per the retention rule of `docs/PACKAGING.md`. It only plans;
//! the workflow applies the deletes. Tags, drafts, prereleases and latest stay.

use std::collections::{HashMap, HashSet};
use std::fmt::Write;

use crate::Release;
use crate::step::{line_of, lines};
use crate::version::release_version;

const KEEP_RECENT: usize = 5;
/// The last line an updater before v0.4.2 can step into; those target a line's first eligible
/// release, so it is kept for lines up to here.
const OLD_STEP_LINE: (u64, u64) = (0, 4);

#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    Keep(Vec<String>),
    Skip(&'static str),
    Delete,
}

#[derive(Debug)]
pub struct Decision {
    pub tag: String,
    pub action: Action,
}

#[derive(Debug)]
pub struct Delete {
    pub id: i64,
    pub tag: String,
    /// Asset count and summed bytes, for the log.
    pub assets: usize,
    pub size: i64,
}

#[derive(Debug)]
pub struct Plan {
    pub decisions: Vec<Decision>,
    pub deletes: Vec<Delete>,
}

/// Plans the published, non-prerelease releases with a plain `vX.Y.Z` tag; all else is skipped.
/// An error leaves nothing to delete.
pub fn plan(releases: &[Release], latest: &str, asset: &str) -> Result<Plan, String> {
    let mut decisions = Vec::new();
    let mut candidates = Vec::new();
    let mut seen = HashSet::new();
    for release in releases {
        let mut skip = |why| {
            decisions.push(Decision {
                tag: release.tag.clone(),
                action: Action::Skip(why),
            });
        };
        if !seen.insert(release.tag.as_str()) {
            skip("duplicate");
        } else if release.draft {
            skip("draft");
        } else if release.prerelease {
            skip("prerelease");
        } else if let Some(version) = release_version(&release.tag) {
            candidates.push((version, release));
        } else {
            skip("not a vX.Y.Z tag");
        }
    }
    candidates.sort_by(|a, b| b.0.cmp(&a.0));
    let Some((highest, _)) = candidates.first() else {
        return Err("no candidate releases".into());
    };
    let current = line_of(highest);
    if !candidates.iter().any(|(_, r)| r.tag == latest) {
        return Err(format!("latest release {latest:?} is not a candidate"));
    }

    let mut reasons: HashMap<String, Vec<String>> = HashMap::new();
    let mut add = |tag: String, why: &str| reasons.entry(tag).or_default().push(why.to_owned());
    let members = lines(candidates.iter().map(|(_, r)| *r), |r| r.eligible(asset));
    for (line, versions) in members {
        if let (Some(first), Some(last)) = (versions.first(), versions.last()) {
            if line <= OLD_STEP_LINE {
                add(format!("v{first}"), "first of minor (pre-v0.4.2 updater)");
            }
            add(format!("v{last}"), "last patch of minor");
        }
    }
    for (_, release) in candidates
        .iter()
        .filter(|(v, _)| line_of(v) == current)
        .take(KEEP_RECENT)
    {
        add(release.tag.clone(), "current minor, last 5");
    }
    add(latest.to_owned(), "releases/latest");

    let mut deletes = Vec::new();
    for (_, release) in candidates {
        let action = match reasons.remove(&release.tag) {
            Some(why) => Action::Keep(why),
            None => {
                if release.id <= 0 {
                    return Err(format!("release {} has no id", release.tag));
                }
                deletes.push(Delete {
                    id: release.id,
                    tag: release.tag.clone(),
                    assets: release.assets.len(),
                    size: release.assets.iter().map(|a| a.size).sum(),
                });
                Action::Delete
            }
        };
        decisions.push(Decision {
            tag: release.tag.clone(),
            action,
        });
    }
    if deletes.iter().any(|d| d.tag == latest) {
        return Err(format!("plan deletes the latest release {latest}"));
    }
    Ok(Plan { decisions, deletes })
}

impl Plan {
    /// The log of the run, one line per release and a total.
    pub fn report(&self) -> String {
        let mut text = String::new();
        let mut deletes = self.deletes.iter();
        for decision in &self.decisions {
            // Writing to a String cannot fail.
            let _ignored = match &decision.action {
                Action::Delete => match deletes.next() {
                    Some(d) => writeln!(
                        text,
                        "delete {} (release id {}, {} assets, {} MB); tag kept",
                        d.tag,
                        d.id,
                        d.assets,
                        d.size / 1_000_000
                    ),
                    None => Ok(()),
                },
                Action::Keep(why) => writeln!(text, "keep {}: {}", decision.tag, why.join("; ")),
                Action::Skip(why) => writeln!(text, "skip {}: {why}", decision.tag),
            };
        }
        let assets: usize = self.deletes.iter().map(|d| d.assets).sum();
        let size: i64 = self.deletes.iter().map(|d| d.size).sum();
        let _ignored = writeln!(
            text,
            "total: {} releases, {} to delete ({assets} assets, {} MB); tags kept",
            self.decisions.len(),
            self.deletes.len(),
            size / 1_000_000
        );
        text
    }

    /// `release id<TAB>tag` per delete, for the workflow.
    pub fn deletes_file(&self) -> String {
        self.deletes
            .iter()
            .map(|d| format!("{}\t{}\n", d.id, d.tag))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Asset;

    const ASSET: &str = "a.dmg";

    /// Ids follow the version, so they are unique and stable across lists.
    fn release(tag: &str) -> Release {
        let id = tag
            .bytes()
            .fold(0_i64, |n, b| n * 31 % 1_000_000_007 + i64::from(b));
        Release {
            id,
            tag: tag.into(),
            assets: vec![Asset {
                name: ASSET.into(),
                state: "uploaded".into(),
                size: 5,
                ..Asset::default()
            }],
            ..Release::default()
        }
    }

    fn releases(tags: &str) -> Vec<Release> {
        tags.split_whitespace().map(release).collect()
    }

    fn bare(id: i64, tag: &str) -> Release {
        Release {
            id,
            tag: tag.into(),
            ..Release::default()
        }
    }

    fn with(mut list: Vec<Release>, more: impl IntoIterator<Item = Release>) -> Vec<Release> {
        list.extend(more);
        list
    }

    fn sorted<'a>(tags: impl Iterator<Item = &'a str>) -> String {
        let mut tags: Vec<&str> = tags.collect();
        tags.sort_unstable();
        tags.join(" ")
    }

    /// Kept and deleted tags, each sorted as text.
    fn outcome(list: &[Release], latest: &str) -> Result<(String, String), String> {
        let plan = plan(list, latest, ASSET)?;
        let kept = plan
            .decisions
            .iter()
            .filter(|d| matches!(d.action, Action::Keep(_)))
            .map(|d| d.tag.as_str());
        Ok((
            sorted(kept),
            sorted(plan.deletes.iter().map(|d| d.tag.as_str())),
        ))
    }

    #[test]
    fn plan_table() {
        let mut other_name = release("v0.3.6");
        other_name.assets[0].name = "sums.txt".into();
        let mut not_uploaded = release("v0.3.2");
        not_uploaded.assets[0].state = "new".into();
        let draft = Release {
            draft: true,
            ..release("v0.3.9")
        };
        let rc = Release {
            prerelease: true,
            ..release("v0.4.1-rc.1")
        };
        let only_pre = Release {
            prerelease: true,
            ..release("v0.4.0")
        };
        type Case<'a> = (
            &'a str,
            Vec<Release>,
            &'a str,
            Result<(&'a str, &'a str), &'a str>,
        );
        let cases: Vec<Case> = vec![
            (
                "live shaped list",
                releases(
                    "v0.3.15 v0.3.14 v0.3.13 v0.3.12 v0.3.11 v0.3.10 v0.3.9 v0.3.6 v0.3.5 v0.3.4 v0.3.3",
                ),
                "v0.3.15",
                Ok((
                    "v0.3.11 v0.3.12 v0.3.13 v0.3.14 v0.3.15 v0.3.3",
                    "v0.3.10 v0.3.4 v0.3.5 v0.3.6 v0.3.9",
                )),
            ),
            (
                "pre-v0.4.2 lines keep first and last",
                releases(
                    "v0.5.0 v0.4.3 v0.4.2 v0.4.1 v0.4.0 v0.3.9 v0.3.8 v0.3.7 v0.3.0 v0.2.4 v0.2.3 v0.2.2 v0.2.1 v0.2.0",
                ),
                "v0.5.0",
                Ok((
                    "v0.2.0 v0.2.4 v0.3.0 v0.3.9 v0.4.0 v0.4.3 v0.5.0",
                    "v0.2.1 v0.2.2 v0.2.3 v0.3.7 v0.3.8 v0.4.1 v0.4.2",
                )),
            ),
            (
                "missing .0 keeps lowest with assets",
                releases("v0.5.0 v0.4.4 v0.4.3 v0.4.2 v0.4.1"),
                "v0.5.0",
                Ok(("v0.4.1 v0.4.4 v0.5.0", "v0.4.2 v0.4.3")),
            ),
            (
                "release without assets is deleted unless kept, never first or last",
                with(
                    releases("v0.4.0 v0.3.5 v0.3.4 v0.3.3"),
                    [bare(9001, "v0.3.2"), bare(9002, "v0.3.6")],
                ),
                "v0.4.0",
                Ok(("v0.3.3 v0.3.5 v0.4.0", "v0.3.2 v0.3.4 v0.3.6")),
            ),
            (
                "asset-less .0 is deleted",
                with(
                    releases("v0.5.0 v0.4.3 v0.4.2 v0.4.1"),
                    [bare(9003, "v0.4.0")],
                ),
                "v0.5.0",
                Ok(("v0.4.1 v0.4.3 v0.5.0", "v0.4.0 v0.4.2")),
            ),
            (
                "lines after v0.4 keep only their last",
                releases("v0.6.1 v0.6.0 v0.5.2 v0.5.1 v0.5.0 v0.4.3 v0.4.2 v0.4.1"),
                "v0.6.1",
                Ok(("v0.4.1 v0.4.3 v0.5.2 v0.6.0 v0.6.1", "v0.4.2 v0.5.0 v0.5.1")),
            ),
            (
                "release without the updater asset uploaded is ignored for first and last",
                with(
                    releases("v0.4.0 v0.3.5 v0.3.4 v0.3.3"),
                    [other_name, not_uploaded],
                ),
                "v0.4.0",
                Ok(("v0.3.3 v0.3.5 v0.4.0", "v0.3.2 v0.3.4 v0.3.6")),
            ),
            (
                "draft and prerelease are untouched",
                with(
                    releases("v0.4.0 v0.3.3 v0.3.2 v0.3.1"),
                    [draft, rc, release("nightly")],
                ),
                "v0.4.0",
                Ok(("v0.3.1 v0.3.3 v0.4.0", "v0.3.2")),
            ),
            (
                "fewer than 5 in the current minor",
                releases("v0.4.2 v0.4.1 v0.3.7 v0.3.6 v0.3.5"),
                "v0.4.2",
                Ok(("v0.3.5 v0.3.7 v0.4.1 v0.4.2", "v0.3.6")),
            ),
            (
                "latest lags the highest release",
                releases("v0.4.1 v0.4.0 v0.3.9 v0.3.8"),
                "v0.3.9",
                Ok(("v0.3.8 v0.3.9 v0.4.0 v0.4.1", "")),
            ),
            (
                "latest not a candidate",
                releases("v0.4.0 v0.3.9"),
                "v0.5.0",
                Err("not a candidate"),
            ),
            (
                "latest is a prerelease",
                vec![only_pre],
                "v0.4.0",
                Err("no candidate"),
            ),
            ("empty listing", Vec::new(), "v0.4.0", Err("no candidate")),
            (
                "a delete without a release id",
                with(releases("v0.5.0"), [bare(0, "v0.4.0"), release("v0.4.1")]),
                "v0.5.0",
                Err("has no id"),
            ),
        ];
        for (name, list, latest, want) in cases {
            match (outcome(&list, latest), want) {
                (Ok((kept, deleted)), Ok(want)) => {
                    assert_eq!((kept.as_str(), deleted.as_str()), want, "{name}");
                }
                (Err(got), Err(part)) => assert!(got.contains(part), "{name}: {got}"),
                (got, _) => panic!("{name}: {got:?}"),
            }
        }
    }

    /// A rerun after the deletions applied deletes nothing new.
    #[test]
    fn plan_is_idempotent() {
        let mut list = releases("v0.4.0 v0.3.9 v0.3.8 v0.3.7 v0.3.6 v0.3.5 v0.3.4 v0.3.3");
        let (kept, _) = outcome(&list, "v0.4.0").unwrap();
        let first = plan(&list, "v0.4.0", ASSET).unwrap();
        assert!(!first.deletes.is_empty());
        let gone: HashSet<i64> = first.deletes.iter().map(|d| d.id).collect();
        assert!(gone.iter().all(|id| list.iter().any(|r| r.id == *id)));
        list.retain(|r| !gone.contains(&r.id));
        assert_eq!(outcome(&list, "v0.4.0").unwrap(), (kept, String::new()));
    }
}
