use std::collections::HashMap;

use gpui::{Global, Rgba};

const CSS: &str = include_str!("../../../../packages/theme/src/tokens.css");

/// App design tokens, read by name from `packages/theme/src/tokens.css`.
pub struct Tokens(HashMap<String, String>);

impl Global for Tokens {}

impl Tokens {
    pub fn load() -> Self {
        Self::parse(CSS)
    }

    fn parse(css: &str) -> Self {
        let css = strip_comments(css);
        let mut map = HashMap::new();
        let mut rest = css.as_str();
        while let Some(at) = rest.find("--kira-") {
            rest = &rest[at + 2..];
            let end = rest
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
                .unwrap_or(rest.len());
            let name = &rest[..end];
            let after = rest[end..].trim_start();
            rest = &rest[end..];
            // `--kira-x` without a colon is a reference inside `var()`.
            let Some(value) = after.strip_prefix(':') else {
                continue;
            };
            let stop = value.find(';').unwrap_or(value.len());
            map.insert(name.to_owned(), value[..stop].trim().to_owned());
            rest = &value[stop..];
        }
        Self(map)
    }

    /// Value with `var(--x)` references followed. `name` has no `--` prefix.
    pub fn raw(&self, name: &str) -> &str {
        let key = format!("kira-{name}");
        let mut value = self
            .0
            .get(&key)
            .unwrap_or_else(|| panic!("token --{key} missing"))
            .as_str();
        while let Some(inner) = value
            .strip_prefix("var(--")
            .and_then(|v| v.strip_suffix(')'))
        {
            value = self
                .0
                .get(inner)
                .unwrap_or_else(|| panic!("token --{inner} missing, referenced by --{key}"));
        }
        value
    }

    pub fn color(&self, name: &str) -> Rgba {
        let value = self.raw(name);
        Rgba::try_from(value)
            .unwrap_or_else(|_| panic!("token --kira-{name} is not a hex colour: {value}"))
    }

    /// Hex text, validated, for `ThemeConfig` fields.
    pub fn hex(&self, name: &str) -> String {
        self.color(name);
        self.raw(name).to_owned()
    }

    /// `Npx`, or `calc(var(--x) +/- Npx)`.
    pub fn px(&self, name: &str) -> f32 {
        let value = self.raw(name);
        parse_px(self, value)
            .unwrap_or_else(|| panic!("token --kira-{name} is not a px length: {value}"))
    }
}

fn parse_px(tokens: &Tokens, value: &str) -> Option<f32> {
    if let Some(n) = value.strip_suffix("px") {
        return n.trim().parse().ok();
    }
    let inner = value.strip_prefix("calc(")?.strip_suffix(')')?;
    let (base, sign, delta) = {
        let (base, rest) = inner.split_once(' ')?;
        let (sign, delta) = rest.trim().split_once(' ')?;
        (base, sign, delta)
    };
    let base = base.strip_prefix("var(--kira-")?.strip_suffix(')')?;
    let base = tokens.px(base);
    let delta: f32 = delta.strip_suffix("px")?.trim().parse().ok()?;
    match sign {
        "+" => Some(base + delta),
        "-" => Some(base - delta),
        _ => None,
    }
}

fn strip_comments(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(start) = rest.find("/*") {
        out.push_str(&rest[..start]);
        rest = match rest[start..].find("*/") {
            Some(end) => &rest[start + end + 2..],
            None => "",
        };
    }
    out.push_str(rest);
    out
}
