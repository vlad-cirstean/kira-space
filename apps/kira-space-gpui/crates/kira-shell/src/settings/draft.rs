//! The pending patch: what the panes wrote that differs from the settings the dialog opened on.

use kira_wire::model::{Settings, SettingsPatch};
use serde_json::Value;

/// `patch` without the leaves that hold their `base` value, so a change and its revert sends
/// nothing. `None` when nothing is left.
pub(crate) fn pending(patch: &SettingsPatch, base: &Settings) -> Option<SettingsPatch> {
    let (Ok(mut patch), Ok(base)) = (serde_json::to_value(patch), serde_json::to_value(base))
    else {
        return None;
    };
    let sections = patch.as_object_mut()?;
    for (section, leaves) in sections.iter_mut() {
        if let Some(leaves) = leaves.as_object_mut() {
            leaves.retain(|leaf, value| {
                !value.is_null() && base.get(section).and_then(|s| s.get(leaf)) != Some(value)
            });
        }
    }
    sections.retain(|_, leaves| leaves.as_object().is_some_and(|l| !l.is_empty()));
    if sections.is_empty() {
        return None;
    }
    serde_json::from_value(Value::Object(sections.clone())).ok()
}

/// `base` with `patch` applied: what the panes show.
pub(crate) fn merged(base: &Settings, patch: &SettingsPatch) -> Settings {
    let (Ok(mut value), Ok(patch)) = (serde_json::to_value(base), serde_json::to_value(patch))
    else {
        return base.clone();
    };
    for (section, leaves) in patch.as_object().into_iter().flatten() {
        for (leaf, set) in leaves.as_object().into_iter().flatten() {
            if !set.is_null()
                && let Some(slot) = value.get_mut(section).and_then(|s| s.get_mut(leaf))
            {
                *slot = set.clone();
            }
        }
    }
    serde_json::from_value(value).unwrap_or_else(|_| base.clone())
}
