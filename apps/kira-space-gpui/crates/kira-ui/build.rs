//! Generates `tokens` from `packages/theme/src/tokens.css`. A token the app reads is a
//! constant, so a name the file lacks fails the build. A dangling `var()` fails it too.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::PathBuf;

const CSS: &str = "../../../../packages/theme/src/tokens.css";

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed={CSS}");
    let css = std::fs::read_to_string(CSS).unwrap_or_else(|e| panic!("{CSS}: {e}"));
    let tokens = parse(&strip_comments(&css));
    let mut colours = String::new();
    let mut lengths = String::new();
    let mut times = String::new();
    let mut numbers = String::new();
    for name in tokens.keys() {
        let Some(value) = resolve(&tokens, name, &mut Vec::new()) else {
            continue;
        };
        let konst = name
            .trim_start_matches("kira-")
            .replace('-', "_")
            .to_uppercase();
        if let Some((rgb, alpha)) = colour(&value) {
            writeln!(
                colours,
                "    /// `--{name}`\n    pub const {konst}: Colour = Colour::new(0x{rgb:06x}, {alpha:?});"
            )?;
        } else if let Some(px) = length(&tokens, &value) {
            writeln!(
                lengths,
                "    /// `--{name}`\n    pub const {konst}: f32 = {px:?};"
            )?;
        } else if let Some(ms) = value
            .strip_suffix("ms")
            .and_then(|n| n.trim().parse::<f32>().ok())
        {
            writeln!(
                times,
                "    /// `--{name}`\n    pub const {konst}: f32 = {ms:?};"
            )?;
        } else if let Ok(n) = value.parse::<f32>() {
            writeln!(
                numbers,
                "    /// `--{name}`\n    pub const {konst}: f32 = {n:?};"
            )?;
        }
    }
    let out = format!(
        "pub mod colours {{\n    use super::Colour;\n{colours}}}\n\
         pub mod lengths {{\n{lengths}}}\n\
         /// Milliseconds.\npub mod times {{\n{times}}}\n\
         pub mod numbers {{\n{numbers}}}\n"
    );
    let dir = PathBuf::from(std::env::var("OUT_DIR")?);
    std::fs::write(dir.join("tokens.rs"), out)?;
    Ok(())
}

fn strip_comments(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(start) = rest.find("/*") {
        out.push_str(&rest[..start]);
        rest = rest[start..]
            .find("*/")
            .map_or("", |end| &rest[start + end + 2..]);
    }
    out.push_str(rest);
    out
}

/// `--kira-*` declarations by name.
fn parse(css: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for declaration in css.split(';') {
        let declaration = declaration.rsplit(['{', '}']).next().unwrap_or("").trim();
        let Some((name, value)) = declaration
            .strip_prefix("--")
            .and_then(|d| d.split_once(':'))
        else {
            continue;
        };
        let name = name.trim();
        if name.starts_with("kira-") && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        {
            let value = value
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .replace("( ", "(")
                .replace(" )", ")");
            map.insert(name.to_owned(), value);
        }
    }
    map
}

/// The value with `var(--x)` aliases followed. A dangling reference fails the build.
fn resolve(
    tokens: &BTreeMap<String, String>,
    name: &str,
    seen: &mut Vec<String>,
) -> Option<String> {
    assert!(
        !seen.contains(&name.to_owned()),
        "token --{name} refers to itself"
    );
    seen.push(name.to_owned());
    let value = tokens.get(name)?;
    match value
        .strip_prefix("var(--")
        .and_then(|v| v.strip_suffix(')'))
    {
        Some(inner) if !inner.contains(',') => Some(
            resolve(tokens, inner, seen)
                .unwrap_or_else(|| panic!("--{name} refers to missing --{inner}")),
        ),
        _ => Some(value.clone()),
    }
}

/// `#rrggbb`, or `rgb(r g b / a)`.
fn colour(value: &str) -> Option<(u32, f32)> {
    if let Some(hex) = value.strip_prefix('#').filter(|h| h.len() == 6) {
        return Some((u32::from_str_radix(hex, 16).ok()?, 1.0));
    }
    let inner = value.strip_prefix("rgb(")?.strip_suffix(')')?;
    let (rgb, alpha) = inner.split_once('/')?;
    let [r, g, b]: [u32; 3] = rgb
        .split_whitespace()
        .map(|n| n.parse().ok())
        .collect::<Option<Vec<_>>>()?
        .try_into()
        .ok()?;
    Some(((r << 16) | (g << 8) | b, alpha.trim().parse().ok()?))
}

/// `Npx`, or `calc(var(--x) +/- Npx)`.
fn length(tokens: &BTreeMap<String, String>, value: &str) -> Option<f32> {
    if let Some(n) = value.strip_suffix("px") {
        return n.trim().parse().ok();
    }
    let inner = value.strip_prefix("calc(")?.strip_suffix(')')?;
    let (base, rest) = inner.split_once(' ')?;
    let (sign, delta) = rest.trim().split_once(' ')?;
    let base = base.strip_prefix("var(--")?.strip_suffix(')')?;
    let base = length(tokens, &resolve(tokens, base, &mut Vec::new())?)?;
    let delta: f32 = delta.strip_suffix("px")?.trim().parse().ok()?;
    match sign {
        "+" => Some(base + delta),
        "-" => Some(base - delta),
        _ => None,
    }
}
