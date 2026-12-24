//! What an exec rule's entries may look like, and what a tool's rules add up to. The backend stays
//! authoritative: this catches typos before Save.

use kira_wire::bridge::ExecTool;
use kira_wire::execcmd::{Action, Levels};
use kira_wire::execrules::Rule;

/// A port, when the text ends in one.
fn port_ok(port: &str) -> bool {
    port.is_empty()
        || port.strip_prefix(':').is_some_and(|digits| {
            (1..=5).contains(&digits.len())
                && digits.bytes().all(|b| b.is_ascii_digit())
                && digits
                    .parse::<u32>()
                    .is_ok_and(|n| (1..=65535).contains(&n))
        })
}

fn label_ok(label: &str) -> bool {
    !label.is_empty()
        && !label.starts_with('-')
        && !label.ends_with('-')
        && label
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// `*`, `host`, `host:port`, `*.domain` or a bracketed IPv6 address.
fn host_ok(entry: &str) -> bool {
    if entry == "*" {
        return true;
    }
    if let Some(rest) = entry.strip_prefix('[') {
        return rest.split_once(']').is_some_and(|(address, port)| {
            !address.is_empty()
                && address
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() || b == b':' || b == b'.')
                && port_ok(port)
        });
    }
    let entry = entry.strip_prefix("*.").unwrap_or(entry);
    let (name, port) = entry.split_at(entry.find(':').unwrap_or(entry.len()));
    name.split('.').all(label_ok) && port_ok(port)
}

pub(super) fn target_ok(tool: &ExecTool, entry: &str) -> bool {
    if tool.target == "host" {
        return host_ok(entry);
    }
    !entry.is_empty()
        && entry
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"@._:/*-".contains(&b))
}

/// The defaults in force for a tool: the stored ones, else its built-in ones.
pub(super) fn levels(
    tool: &ExecTool,
    stored: &std::collections::BTreeMap<String, Levels>,
) -> Levels {
    stored.get(&tool.binary).unwrap_or(&tool.defaults).clone()
}

pub(super) fn level<'a>(levels: &'a Levels, effect: &str) -> &'a Action {
    match effect {
        "read" => &levels.read,
        "write" => &levels.write,
        _ => &levels.destructive,
    }
}

/// An allow rule for any target runs every matching command without asking.
pub(super) fn allows_any<'a>(mut rules: impl Iterator<Item = &'a Rule>) -> bool {
    rules.any(|r| r.action == Action::ALLOW && r.targets.iter().any(|t| t == "*"))
}

#[cfg(test)]
mod tests {
    use super::host_ok;

    #[test]
    fn host_entries() {
        for good in [
            "*",
            "localhost",
            "localhost:3000",
            "*.example.com",
            "a-b.example.com:443",
            "[::1]",
            "[::1]:8080",
        ] {
            assert!(host_ok(good), "{good}");
        }
        for bad in [
            "", "http://x", "x:0", "x:65536", "x:", "-x.com", "x-.com", "a..b", "a/b", "*x.com",
            "[::1",
        ] {
            assert!(!host_ok(bad), "{bad}");
        }
    }
}
