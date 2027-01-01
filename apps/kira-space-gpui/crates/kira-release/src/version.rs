use semver::Version;

/// A release tag is exactly `vX.Y.Z`: no shorthand, prerelease or build suffix.
pub fn release_version(tag: &str) -> Option<Version> {
    let version = Version::parse(tag.strip_prefix('v')?).ok()?;
    (version.pre.is_empty() && version.build.is_empty()).then_some(version)
}

/// A version with or without the `v`, as the build info and a tag write it.
pub(crate) fn running_version(text: &str) -> Option<Version> {
    Version::parse(text.strip_prefix('v').unwrap_or(text)).ok()
}

/// An untagged build reports `0.0.0`, `0.0.0-dev` or `0.0.0-unknown` and never checks.
pub fn is_release_build(version: &str) -> bool {
    !matches!(version, "0.0.0" | "0.0.0-dev" | "0.0.0-unknown")
        && running_version(version).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_tagged_build_is_a_release_build() {
        for (version, want) in [
            ("0.0.0", false),
            ("0.0.0-dev", false),
            ("0.0.0-unknown", false),
            ("1.3.0", true),
            ("v1.3.0", true),
            ("1.3.0-rc.1", true),
            ("not-a-version", false),
        ] {
            assert_eq!(is_release_build(version), want, "{version}");
        }
    }

    #[test]
    fn the_v_is_optional_on_a_running_version_and_required_on_a_tag() {
        assert_eq!(running_version("1.3.0"), running_version("v1.3.0"));
        assert!(release_version("v1.3.0").is_some());
        for tag in [
            "1.3.0",
            "v1.3",
            "v1.3.0-rc.1",
            "v1.3.0+7",
            "v01.3.0",
            "vv1.3.0",
        ] {
            assert!(release_version(tag).is_none(), "{tag}");
        }
    }
}
