//! The app's translator: one per locale, set with the clock, so a message parses once.

use gpui::{App, Global, SharedString};
use kira_i18n::format::Locale;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::common;
use kira_i18n::{Arg, Translator};
use kira_ui::forms::ToggleItem;
use kira_ui::picker::ComboboxLabels;

struct Text(Translator);

/// Params every message may use without the call passing them, kept across a locale change.
#[derive(Default)]
struct Defaults(Vec<(String, Arg)>);

impl Global for Defaults {}

impl Global for Text {}

/// Sets the translator of `locale`. [`crate::clock::Clock`] calls this with its own locale.
pub(crate) fn install(locale: Locale, cx: &mut App) {
    let mut translator = Translator::new(locale);
    translator.set_defaults(cx.default_global::<Defaults>().0.clone());
    cx.set_global(Text(translator));
}

/// The last `/` segment; all of a path that has none, empty after a trailing `/`.
pub fn base_name(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, name)| name)
}

/// Each part trimmed, the empty ones dropped.
pub fn filled<'a>(parts: impl Iterator<Item = &'a str>) -> Vec<String> {
    parts
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The seven characters a commit is named by; all of a shorter one.
pub fn short_sha(sha: &str) -> &str {
    sha.get(..7).unwrap_or(sha)
}

/// Wraps every message in `⟦ ⟧`, so a spec sees text that bypassed the catalog.
pub fn set_pseudo(locale: Locale, cx: &mut App) {
    let mut translator = Translator::new(locale).pseudo(true);
    translator.set_defaults(cx.default_global::<Defaults>().0.clone());
    cx.set_global(Text(translator));
    cx.refresh_windows();
}

/// The items of a toggle group: each value with its translated label.
pub fn toggle_items(values: &[(&'static str, Message)], cx: &App) -> Vec<ToggleItem> {
    values
        .iter()
        .map(|(value, label)| ToggleItem {
            value: SharedString::new_static(value),
            label: t(cx, *label, &[]).into(),
            icon: None,
        })
        .collect()
}

/// Sets the params every message can use, such as the active agent's names.
pub fn set_message_defaults(defaults: Vec<(String, Arg)>, cx: &mut App) {
    cx.set_global(Defaults(defaults.clone()));
    cx.global_mut::<Text>().0.set_defaults(defaults);
}

/// The catalog text of `message` in the app's locale, parameters filled in.
pub fn t(cx: &App, message: Message, params: &[(&str, Arg)]) -> String {
    cx.global::<Text>().0.t(message, params)
}

/// Runs `run` when the app's catalog changes, for a view that keeps translated text.
pub fn observe_locale<V: 'static>(
    cx: &mut gpui::Context<V>,
    run: impl FnMut(&mut V, &mut gpui::Context<V>) + 'static,
) -> gpui::Subscription {
    cx.observe_global::<Text>(run)
}

/// The texts every picker's own controls share.
pub fn picker_labels(cx: &App) -> ComboboxLabels {
    ComboboxLabels::new(
        t(cx, common::ACTION_SHOW_MORE_LABEL, &[]),
        t(cx, common::PICKER_CURRENT_LABEL, &[]),
    )
}
