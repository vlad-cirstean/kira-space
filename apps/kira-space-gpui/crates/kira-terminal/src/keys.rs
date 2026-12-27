//! Keystrokes to the bytes xterm sends for them. Text keys answer nothing: the platform composes
//! them and hands the text to the input handler.

use alacritty_terminal::term::TermMode;
use gpui::Keystroke;

/// The control character of a key held with Control, as xterm maps it.
fn control_code(key: &str) -> Option<u8> {
    let &[byte] = key.as_bytes() else {
        return None;
    };
    Some(match byte {
        b'a'..=b'z' | b'[' | b'\\' | b']' => byte & 0x1f,
        b'2' | b'@' => 0x00,
        b'3' => 0x1b,
        b'4' => 0x1c,
        b'5' => 0x1d,
        b'6' | b'^' => 0x1e,
        b'7' | b'/' | b'_' => 0x1f,
        b'8' => 0x7f,
        _ => return None,
    })
}

/// `mac` decides Option: it types the layout's own characters there, and is Meta elsewhere.
pub(crate) fn encode(key: &Keystroke, mode: TermMode, mac: bool) -> Option<Vec<u8>> {
    let m = key.modifiers;
    if m.platform {
        return None;
    }
    // xterm's modifier parameter.
    let modifier = 1 + u8::from(m.shift) + 2 * u8::from(m.alt) + 4 * u8::from(m.control);
    let cursor = |letter: char| {
        if modifier > 1 {
            format!("\x1b[1;{modifier}{letter}")
        } else if mode.contains(TermMode::APP_CURSOR) {
            format!("\x1bO{letter}")
        } else {
            format!("\x1b[{letter}")
        }
    };
    let tilde = |code: u8| {
        if modifier > 1 {
            format!("\x1b[{code};{modifier}~")
        } else {
            format!("\x1b[{code}~")
        }
    };
    let function = |letter: char| {
        if modifier > 1 {
            format!("\x1b[1;{modifier}{letter}")
        } else {
            format!("\x1bO{letter}")
        }
    };
    let text = match key.key.as_str() {
        // Shift+Enter sends ESC CR, as in the web renderer: a newline in Claude Code and zsh.
        "enter" if m.shift || m.alt => "\x1b\r".into(),
        "enter" => "\r".into(),
        "backspace" if m.control => "\x08".into(),
        "backspace" if m.alt => "\x1b\x7f".into(),
        "backspace" => "\x7f".into(),
        "tab" if m.shift => "\x1b[Z".into(),
        "tab" => "\t".into(),
        "escape" => "\x1b".into(),
        "space" if m.control => "\0".into(),
        "up" => cursor('A'),
        "down" => cursor('B'),
        "right" => cursor('C'),
        "left" => cursor('D'),
        "home" => cursor('H'),
        "end" => cursor('F'),
        "insert" => tilde(2),
        "delete" => tilde(3),
        "pageup" => tilde(5),
        "pagedown" => tilde(6),
        "f1" => function('P'),
        "f2" => function('Q'),
        "f3" => function('R'),
        "f4" => function('S'),
        "f5" => tilde(15),
        "f6" => tilde(17),
        "f7" => tilde(18),
        "f8" => tilde(19),
        "f9" => tilde(20),
        "f10" => tilde(21),
        "f11" => tilde(23),
        "f12" => tilde(24),
        name => {
            if m.control {
                let code = control_code(name)?;
                let mut out = if m.alt { vec![0x1b] } else { Vec::new() };
                out.push(code);
                return Some(out);
            }
            let typed = key
                .key_char
                .as_deref()
                .is_some_and(|c| !c.is_empty() && !c.chars().any(char::is_control));
            if !m.alt || (mac && typed) {
                return None;
            }
            let name = if name == "space" { " " } else { name };
            if name.chars().count() != 1 {
                return None;
            }
            let meta = if m.shift {
                name.to_uppercase()
            } else {
                name.to_owned()
            };
            format!("\x1b{meta}")
        }
    };
    Some(text.into_bytes())
}

#[cfg(test)]
mod tests {
    use gpui::Modifiers;

    use super::*;

    #[test]
    fn option_types_on_a_mac_and_is_meta_elsewhere() {
        let press = |key: &str, key_char: Option<&str>, modifiers: Modifiers, mac: bool| {
            let key = Keystroke {
                modifiers,
                key: key.into(),
                key_char: key_char.map(str::to_owned),
            };
            encode(&key, TermMode::NONE, mac).map(|b| String::from_utf8_lossy(&b).into_owned())
        };
        let (alt, control, none) = (Modifiers::alt(), Modifiers::control(), Modifiers::none());
        let shift_alt = Modifiers { shift: true, ..alt };
        // A German layout's Option+L is `@`: left for the input handler.
        assert_eq!(press("l", Some("@"), alt, true), None);
        assert_eq!(press("l", None, alt, false).as_deref(), Some("\x1bl"));
        assert_eq!(press("b", None, shift_alt, false).as_deref(), Some("\x1bB"));
        assert_eq!(press("space", None, alt, false).as_deref(), Some("\x1b "));
        // Plain text and dead keys are composed by the platform.
        assert_eq!(press("a", Some("a"), none, false), None);
        assert_eq!(press("^", Some("^"), none, true), None);
        for (key, code) in [
            ("/", "\x1f"),
            ("_", "\x1f"),
            ("^", "\x1e"),
            ("2", "\0"),
            ("8", "\x7f"),
        ] {
            assert_eq!(
                press(key, None, control, false).as_deref(),
                Some(code),
                "{key}"
            );
        }
    }
}
