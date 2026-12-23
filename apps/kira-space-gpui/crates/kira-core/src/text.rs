//! The app's translator: one per locale, set with the clock, so a message parses once.

use gpui::{App, Global};
use kira_i18n::format::Locale;
use kira_i18n::message::Message;
use kira_i18n::{Arg, Translator};

struct Text(Translator);

impl Global for Text {}

/// Sets the translator of `locale`. [`crate::clock::Clock`] calls this with its own locale.
pub(crate) fn install(locale: Locale, cx: &mut App) {
    cx.set_global(Text(Translator::new(locale)));
}

/// The catalog text of `message` in the app's locale, parameters filled in.
pub fn t(cx: &App, message: Message, params: &[(&str, Arg)]) -> String {
    cx.global::<Text>().0.t(message, params)
}
