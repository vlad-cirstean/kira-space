//! Reads of `packages/theme/src/tokens.css` shared by the build script of `kira-ui` and the
//! harness. No dependencies, so a build script compiles it fast.

/// `css` without its `/* */` comments.
pub fn strip_comments(css: &str) -> String {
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

/// `Npx`, or `calc(var(--x) +/- Npx)`. `base` gives the length of `x` (the name without `--`).
pub fn length(value: &str, base: impl FnOnce(&str) -> Option<f32>) -> Option<f32> {
    if let Some(n) = value.strip_suffix("px") {
        return n.trim().parse().ok();
    }
    let inner = value.strip_prefix("calc(")?.strip_suffix(')')?;
    let (base_var, rest) = inner.split_once(' ')?;
    let (sign, delta) = rest.trim().split_once(' ')?;
    let base = base(base_var.strip_prefix("var(--")?.strip_suffix(')')?)?;
    let delta: f32 = delta.strip_suffix("px")?.trim().parse().ok()?;
    match sign {
        "+" => Some(base + delta),
        "-" => Some(base - delta),
        _ => None,
    }
}
