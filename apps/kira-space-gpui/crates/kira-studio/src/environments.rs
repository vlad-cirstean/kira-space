//! Environments and their variables, read by collections, requests and automations.

pub mod config_form;
pub mod file_form;
pub mod matrix;

use kira_core::text::base_name;
use kira_wire::model::Environment;

/// No environment: what every consumer starts with.
pub const BINDING_OFF: &str = "off";
/// The app-wide active environment at use time.
pub const BINDING_ACTIVE: &str = "active";

/// The stem of an environment's file: what a binding pins.
pub fn environment_stem(environment: &Environment) -> &str {
    let file = environment.file.as_str();
    file.strip_suffix(".environment.yaml").unwrap_or(file)
}

/// The app-wide active environment.
pub fn active_environment(list: &[Environment]) -> Option<&Environment> {
    list.iter().find(|e| e.is_active)
}

/// The environment id a send under `binding` reads; empty is none. `override_id` is the in-memory
/// pick of an incognito tab on the active binding.
pub fn resolve_environment_id(
    list: &[Environment],
    binding: &str,
    override_id: Option<&str>,
) -> String {
    match binding {
        BINDING_OFF => String::new(),
        BINDING_ACTIVE => override_id.map_or_else(
            || active_environment(list).map_or_else(String::new, |e| e.id.clone()),
            str::to_owned,
        ),
        stem => list
            .iter()
            .find(|e| environment_stem(e) == stem)
            .map_or_else(String::new, |e| e.id.clone()),
    }
}

/// The name a variables file goes by when its own is unread: the file's stem.
pub fn environment_name(file: &str) -> String {
    let base = base_name(file);
    base.strip_suffix(".yaml")
        .or_else(|| base.strip_suffix(".yml"))
        .unwrap_or(base)
        .to_owned()
}
