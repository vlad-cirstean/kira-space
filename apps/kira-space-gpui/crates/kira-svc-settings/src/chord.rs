//! The global chord of `capture.hotkey`: parsed, canonical and free of the app's menus.

use crate::chords_generated::GLOBAL;

const PUNCTUATION: &str = ",./;'[]-=`";

#[derive(Debug, PartialEq, Eq)]
struct Chord {
    key: String,
    cmd_or_ctrl: bool,
    ctrl: bool,
    shift: bool,
    alt: bool,
}

impl Chord {
    /// A chord needs CmdOrCtrl, Ctrl or Alt: Shift alone would grab plain typing.
    fn parse(text: &str) -> Option<Self> {
        let mut parts: Vec<&str> = text.trim().split('+').collect();
        let key = canonical_key(parts.pop()?.trim())?;
        let mut chord = Self {
            key,
            cmd_or_ctrl: false,
            ctrl: false,
            shift: false,
            alt: false,
        };
        for part in parts {
            match part.trim().to_lowercase().as_str() {
                "cmdorctrl" => chord.cmd_or_ctrl = true,
                "ctrl" => chord.ctrl = true,
                "alt" => chord.alt = true,
                "shift" => chord.shift = true,
                _ => return None,
            }
        }
        (chord.cmd_or_ctrl || chord.ctrl || chord.alt).then_some(chord)
    }

    fn accelerator(&self) -> String {
        let mut parts = Vec::new();
        let modifiers = [
            (self.cmd_or_ctrl, "CmdOrCtrl"),
            (self.ctrl, "Ctrl"),
            (self.alt, "Alt"),
            (self.shift, "Shift"),
        ];
        parts.extend(
            modifiers
                .iter()
                .filter(|(on, _)| *on)
                .map(|(_, name)| *name),
        );
        parts.push(&self.key);
        parts.join("+")
    }

    fn conflicts_with_menu(&self) -> bool {
        GLOBAL.iter().any(|menu| {
            menu.key == self.key
                && menu.cmd_or_ctrl == self.cmd_or_ctrl
                && menu.ctrl == self.ctrl
                && menu.shift == self.shift
                && menu.alt == self.alt
        })
    }
}

fn canonical_key(key: &str) -> Option<String> {
    if key.eq_ignore_ascii_case("space") {
        return Some("Space".to_owned());
    }
    let bytes = key.as_bytes();
    match bytes {
        [one] if one.is_ascii_alphabetic() => Some(key.to_ascii_uppercase()),
        [one] if one.is_ascii_digit() || PUNCTUATION.as_bytes().contains(one) => {
            Some(key.to_owned())
        }
        [b'F' | b'f', _] | [b'F' | b'f', _, _] => {
            let number = key.get(1..)?;
            let n: u8 = number.parse().ok()?;
            ((1..=12).contains(&n) && n.to_string() == number).then(|| format!("F{n}"))
        }
        _ => None,
    }
}

/// Whether `text` is a canonical global chord that no app menu accelerator uses.
pub(crate) fn valid_capture_hotkey(text: &str) -> bool {
    Chord::parse(text).is_some_and(|c| c.accelerator() == text && !c.conflicts_with_menu())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_hotkeys() {
        for ok in [
            "CmdOrCtrl+Shift+K",
            "Ctrl+Alt+F12",
            "Alt+Space",
            "CmdOrCtrl+`",
        ] {
            assert!(valid_capture_hotkey(ok), "{ok}");
        }
        for refused in [
            "Shift+K",
            "K",
            "CmdOrCtrl+k",
            "Shift+CmdOrCtrl+K",
            " CmdOrCtrl+Shift+K",
            "CmdOrCtrl+F13",
            "CmdOrCtrl+F01",
            "CmdOrCtrl+F+1",
            "Super+K",
            "CmdOrCtrl+Shift+N",
            "CmdOrCtrl+,",
            "CmdOrCtrl+F",
        ] {
            assert!(!valid_capture_hotkey(refused), "{refused}");
        }
    }
}
