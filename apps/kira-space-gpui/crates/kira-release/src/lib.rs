//! Release rules shared by the app's updater and the two release tools: version tags, the release
//! index, the one-minor-at-a-time step and the retention plan. Pure: no network, no clock.

#![forbid(unsafe_code)]

pub mod consts;
pub mod index;
pub mod retention;
pub mod script;
pub mod step;
pub mod version;

use serde::{Deserialize, Deserializer};

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Asset {
    #[serde(deserialize_with = "null_default")]
    pub id: i64,
    #[serde(deserialize_with = "null_default")]
    pub name: String,
    #[serde(deserialize_with = "null_default")]
    pub state: String,
    #[serde(deserialize_with = "null_default")]
    pub size: i64,
    /// `sha256:<hex>`, computed by GitHub. Old assets have none.
    #[serde(deserialize_with = "null_default")]
    pub digest: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Release {
    /// Read by retention only.
    #[serde(deserialize_with = "null_default")]
    pub id: i64,
    #[serde(rename = "tag_name", deserialize_with = "null_default")]
    pub tag: String,
    #[serde(deserialize_with = "null_default")]
    pub draft: bool,
    #[serde(deserialize_with = "null_default")]
    pub prerelease: bool,
    #[serde(deserialize_with = "null_default")]
    pub assets: Vec<Asset>,
}

impl Release {
    pub fn has_asset(&self, name: &str) -> bool {
        self.assets
            .iter()
            .any(|a| a.name == name && a.state == "uploaded" && a.size > 0)
    }

    /// Updater and retention both use it, so they never disagree on the members of a line.
    pub fn eligible(&self, asset: &str) -> bool {
        !self.draft && !self.prerelease && self.has_asset(asset)
    }
}

fn null_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

/// Accepts an array of pages (`gh api --paginate --slurp`), a flat array of releases, or a mix.
pub fn decode_releases(data: &[u8]) -> Result<Vec<Release>, String> {
    let fail = |what: &str, e: serde_json::Error| format!("decode {what}: {e}");
    let items: Vec<serde_json::Value> =
        serde_json::from_slice(data).map_err(|e| fail("releases", e))?;
    let mut out = Vec::new();
    for item in items {
        if item.is_array() {
            let page: Vec<Release> =
                serde_json::from_value(item).map_err(|e| fail("releases page", e))?;
            out.extend(page);
        } else {
            out.push(serde_json::from_value(item).map_err(|e| fail("release", e))?);
        }
    }
    Ok(out)
}
