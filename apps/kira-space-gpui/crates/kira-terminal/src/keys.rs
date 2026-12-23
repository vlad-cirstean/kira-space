//! Keystrokes to the bytes xterm sends for them.

use alacritty_terminal::term::TermMode;
use gpui::Keystroke;

pub(crate) fn encode(key: &Keystroke, mode: TermMode) -> Option<Vec<u8>> {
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
                let &[byte] = name.as_bytes() else {
                    return None;
                };
                let code = match byte {
                    b'a'..=b'z' | b'[' | b'\\' | b']' => byte & 0x1f,
                    _ => return None,
                };
                let mut out = if m.alt { vec![0x1b] } else { Vec::new() };
                out.push(code);
                return Some(out);
            }
            if m.alt {
                return (name.chars().count() == 1).then(|| format!("\x1b{name}").into_bytes());
            }
            key.key_char.clone()?
        }
    };
    Some(text.into_bytes())
}
