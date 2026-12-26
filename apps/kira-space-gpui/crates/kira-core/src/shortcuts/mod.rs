//! Key chords. The table is generated from the TypeScript one, which the web and the phone read.

// The generator writes one line per entry.
#[rustfmt::skip]
pub mod generated;

use std::collections::HashSet;
use std::rc::Rc;

use gpui::{
    Action, App, Global, KeyBinding, KeyBindingContextPredicate, NoAction, OperatingSystem,
};

use crate::log;

pub use generated::{MODULE_SHORTCUTS, SHORTCUTS, ShortcutId};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chord {
    /// The key as the TypeScript table names it, `Return` or `F2`.
    pub key: &'static str,
    /// Cmd on macOS, Ctrl elsewhere.
    pub cmd_or_ctrl: bool,
    /// Control on every platform.
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

/// Where a chord is live.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    Global,
    View,
    Tree,
    Grid,
    Form,
    Editor,
    List,
    Prompt,
    Panel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Binding {
    pub id: ShortcutId,
    pub scope: Scope,
    pub chord: Chord,
    /// Replaces `chord` on macOS.
    pub mac: Option<Chord>,
}

impl Scope {
    /// The key context a view sets on the element that owns this scope's chords; `None` for chords
    /// live everywhere.
    pub const fn key_context(self) -> Option<&'static str> {
        match self {
            Self::Global => None,
            Self::View => Some("KiraView"),
            Self::Tree => Some("KiraTree"),
            Self::Grid => Some("KiraGrid"),
            Self::Form => Some("KiraForm"),
            Self::Editor => Some("KiraEditor"),
            Self::List => Some("KiraList"),
            Self::Prompt => Some("KiraPrompt"),
            Self::Panel => Some("KiraPanel"),
        }
    }
}

impl Binding {
    /// The chord that is live on the platform.
    pub fn chord_for(&self, mac: bool) -> Chord {
        match self.mac {
            Some(chord) if mac => chord,
            _ => self.chord,
        }
    }
}

impl ShortcutId {
    pub fn binding(self) -> &'static Binding {
        // The table has one row per id, which the parity test keeps.
        SHORTCUTS
            .iter()
            .find(|binding| binding.id == self)
            .unwrap_or(&SHORTCUTS[0])
    }
}

impl Chord {
    /// GPUI's spelling, `cmd-shift-n`.
    pub fn keystroke(&self, mac: bool) -> String {
        let mut text = String::new();
        if self.ctrl || (self.cmd_or_ctrl && !mac) {
            text.push_str("ctrl-");
        }
        if self.alt {
            text.push_str("alt-");
        }
        if self.shift {
            text.push_str("shift-");
        }
        if self.cmd_or_ctrl && mac {
            text.push_str("cmd-");
        }
        text.push_str(&gpui_key(self.key));
        text
    }

    /// The `aria-keyshortcuts` form: `Meta+N`, `Control+Shift+P`.
    pub fn aria(&self, mac: bool) -> String {
        let key = match self.key {
            "Return" => "Enter".to_owned(),
            key if key.len() == 1 => key.to_uppercase(),
            key => key.to_owned(),
        };
        [
            (self.ctrl || (self.cmd_or_ctrl && !mac), "Control"),
            (mac && self.cmd_or_ctrl, "Meta"),
            (self.alt, "Alt"),
            (self.shift, "Shift"),
        ]
        .into_iter()
        .filter_map(|(on, name)| on.then_some(name))
        .chain([key.as_str()])
        .collect::<Vec<_>>()
        .join("+")
    }

    /// What a menu or a tooltip shows: `Ctrl+Shift+P`, or `⇧⌘P` on macOS.
    pub fn text(&self, mac: bool) -> String {
        if mac {
            let glyph = match self.key {
                "Return" => "⏎",
                "Backspace" => "⌫",
                "Delete" => "⌦",
                "Tab" => "⇥",
                "Escape" => "⎋",
                key => key,
            };
            let mods = [
                (self.ctrl, "⌃"),
                (self.alt, "⌥"),
                (self.shift, "⇧"),
                (self.cmd_or_ctrl, "⌘"),
            ];
            let mods: String = mods
                .iter()
                .filter(|(on, _)| *on)
                .map(|(_, glyph)| *glyph)
                .collect();
            return format!("{mods}{glyph}");
        }
        let key = match self.key {
            "Return" => "Enter",
            "Escape" => "Esc",
            "ArrowUp" => "Up",
            "ArrowDown" => "Down",
            "ArrowLeft" => "Left",
            "ArrowRight" => "Right",
            key => key,
        };
        let mods = [
            (self.cmd_or_ctrl || self.ctrl, "Ctrl"),
            (self.shift, "Shift"),
            (self.alt, "Alt"),
        ];
        mods.iter()
            .filter(|(on, _)| *on)
            .map(|(_, name)| *name)
            .chain([key])
            .collect::<Vec<_>>()
            .join("+")
    }
}

fn gpui_key(key: &str) -> String {
    match key {
        "Return" => "enter".into(),
        "ArrowUp" => "up".into(),
        "ArrowDown" => "down".into(),
        "ArrowLeft" => "left".into(),
        "ArrowRight" => "right".into(),
        other => other.to_lowercase(),
    }
}

/// The chord of `id` as a menu or tooltip shows it, on the platform of `cx`.
pub fn hint(id: ShortcutId, cx: &App) -> String {
    id.binding().chord_for(is_mac(cx)).text(is_mac(cx))
}

/// [`hint`] with the id and `aria-keyshortcuts` form, for a button or tooltip that runs `id`.
pub fn chord(id: ShortcutId, cx: &App) -> kira_ui::controls::Chord {
    let mac = is_mac(cx);
    let binding = id.binding().chord_for(mac);
    kira_ui::controls::Chord {
        text: binding.text(mac).into(),
        id: Some(id.name().into()),
        aria: Some(binding.aria(mac).into()),
    }
}

pub fn is_mac(cx: &App) -> bool {
    cx.platform_info().os == OperatingSystem::Mac
}

/// What a chord runs: the command registered for `id`.
#[derive(Clone, PartialEq, Action)]
#[action(namespace = kira, no_json)]
pub struct Shortcut {
    pub id: ShortcutId,
}

/// Binds every chord of the generated table, each in its scope's key context. Once, at start.
pub fn bind(cx: &mut App) {
    let dismiss = kira_ui::overlay::DismissChords {
        cancel: chord(ShortcutId::FormCancel, cx),
        hide: chord(ShortcutId::PromptHide, cx),
    };
    cx.set_global(dismiss);
    let mac = is_mac(cx);
    let mut bindings = Vec::with_capacity(SHORTCUTS.len());
    for binding in SHORTCUTS {
        let context = binding
            .scope
            .key_context()
            .and_then(|context| KeyBindingContextPredicate::parse(context).ok())
            .map(Rc::new);
        let keystroke = binding.chord_for(mac).keystroke(mac);
        match KeyBinding::load(
            &keystroke,
            Box::new(Shortcut { id: binding.id }),
            context,
            false,
            None,
            cx,
        ) {
            Ok(bound) => bindings.push(bound),
            Err(error) => log::error(
                "shortcuts",
                &format!("cannot bind {}", binding.id.name()),
                Some(&error),
            ),
        }
    }
    cx.bind_keys(bindings);
}

/// The contexts an app already holds Tab in; a process may run more than one app.
#[derive(Default)]
struct TabContexts(HashSet<&'static str>);

impl Global for TabContexts {}

/// Gives Tab and Shift+Tab to the view in `context`, which the window root would move focus with.
pub fn claim_tab(cx: &mut App, context: &'static str) {
    if cx.default_global::<TabContexts>().0.insert(context) {
        cx.bind_keys([
            KeyBinding::new("tab", NoAction {}, Some(context)),
            KeyBinding::new("shift-tab", NoAction {}, Some(context)),
        ]);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use gpui::{Keystroke, OperatingSystem, TestAppContext};

    use super::{SHORTCUTS, Scope, ShortcutId};

    /// What a chord means, for the check that two do not collide.
    fn identity(chord: super::Chord, mac: bool) -> String {
        chord.keystroke(mac)
    }

    #[test]
    fn each_id_binds_once_per_scope() {
        let mut seen = HashSet::new();
        for binding in SHORTCUTS {
            assert!(
                seen.insert(binding.id.name()),
                "{} twice",
                binding.id.name()
            );
            assert_eq!(binding.id.binding().id, binding.id);
        }
    }

    #[test]
    fn no_chord_repeats_in_a_scope_or_against_global() {
        for mac in [false, true] {
            for (i, a) in SHORTCUTS.iter().enumerate() {
                for b in &SHORTCUTS[i + 1..] {
                    let same = identity(a.chord_for(mac), mac) == identity(b.chord_for(mac), mac);
                    let overlap =
                        a.scope == b.scope || a.scope == Scope::Global || b.scope == Scope::Global;
                    assert!(
                        !(same && overlap),
                        "{} and {} share a chord (mac: {mac})",
                        a.id.name(),
                        b.id.name()
                    );
                }
            }
        }
    }

    #[test]
    fn every_chord_is_a_keystroke_of_gpui() {
        for binding in SHORTCUTS {
            for (mac, os) in [
                (false, OperatingSystem::Linux),
                (true, OperatingSystem::Mac),
            ] {
                let text = binding.chord_for(mac).keystroke(mac);
                assert!(
                    Keystroke::parse_with_os(&text, os).is_ok(),
                    "{}: {text}",
                    binding.id.name()
                );
            }
        }
    }

    #[test]
    fn text_follows_the_platform() {
        let palette = ShortcutId::ViewCommandPalette.binding();
        assert_eq!(palette.chord.text(false), "Ctrl+Shift+P");
        assert_eq!(palette.chord.text(true), "⇧⌘P");
        let delete = ShortcutId::GridDeleteRows.binding();
        assert_eq!(delete.chord_for(false).text(false), "Delete");
        assert_eq!(delete.chord_for(true).text(true), "⌘⌫");
        assert_eq!(delete.chord_for(true).keystroke(true), "cmd-backspace");
        let suggest = ShortcutId::EditorSuggest.binding();
        assert_eq!(suggest.chord.keystroke(true), "ctrl-space");
    }

    #[gpui::test]
    fn binding_the_table_adds_every_chord(cx: &mut TestAppContext) {
        cx.update(|cx| {
            super::bind(cx);
            assert_eq!(
                cx.key_bindings().borrow().bindings().count(),
                SHORTCUTS.len()
            );
        });
    }
}
