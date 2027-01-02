use std::collections::BTreeMap;

use semver::Version;

use crate::Release;
use crate::version::{release_version, running_version};

/// Major and minor.
pub type LineKey = (u64, u64);

pub fn line_of(version: &Version) -> LineKey {
    (version.major, version.minor)
}

/// Releases with a plain tag that pass `eligible`, grouped by line; lines and versions ascending
/// and unique.
pub fn lines<'a>(
    releases: impl IntoIterator<Item = &'a Release>,
    eligible: impl Fn(&Release) -> bool,
) -> BTreeMap<LineKey, Vec<Version>> {
    let mut lines: BTreeMap<LineKey, Vec<Version>> = BTreeMap::new();
    for release in releases {
        let Some(version) = release_version(&release.tag) else {
            continue;
        };
        if eligible(release) {
            lines.entry(line_of(&version)).or_default().push(version);
        }
    }
    for versions in lines.values_mut() {
        versions.sort();
        versions.dedup();
    }
    lines
}

/// The answer for one running version; versions carry no `v`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Step {
    /// Next version to install; empty when none.
    pub target: String,
    /// Highest eligible release; empty when none.
    pub newest: String,
    /// `target` is not `newest`.
    pub stepped: bool,
}

/// The target is the newest eligible release of the first line, from the current one on, that has
/// one newer than current: one minor at a time, landing on each minor's last patch. It is always
/// strictly newer than current, so a downgrade is never offered.
pub fn next_step(current: &str, releases: &[Release], asset: &str) -> Step {
    let Some(current) = running_version(current) else {
        return Step::default();
    };
    let lines = lines(releases, |r| r.eligible(asset));
    let Some(newest) = lines.values().next_back().and_then(|v| v.last()) else {
        return Step::default();
    };
    let target = lines
        .range(line_of(&current)..)
        .filter_map(|(_, versions)| versions.last())
        .find(|top| top.cmp_precedence(&current).is_gt());
    Step {
        target: target.map(ToString::to_string).unwrap_or_default(),
        newest: newest.to_string(),
        stepped: target.is_some_and(|t| t != newest),
    }
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    use super::*;

    #[derive(Deserialize)]
    struct Case {
        name: String,
        current: String,
        releases: Option<Vec<Release>>,
        target: String,
        newest: String,
        stepped: bool,
    }

    #[test]
    fn next_step_table() {
        let cases: Vec<Case> =
            serde_json::from_str(include_str!("../testdata/next_step.json")).unwrap();
        for case in cases {
            let want = Step {
                target: case.target,
                newest: case.newest,
                stepped: case.stepped,
            };
            let got = next_step(&case.current, &case.releases.unwrap_or_default(), "app.dmg");
            assert_eq!(got, want, "{}", case.name);
        }
    }
}
