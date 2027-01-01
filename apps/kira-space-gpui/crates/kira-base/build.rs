//! Writes the identity hues and their rest bands from `packages/theme/src/tokens.css`, in the order
//! of its `--kira-hue-<name>-band` block, which is the slot order.

use std::error::Error;
use std::fmt::Write as _;
use std::path::PathBuf;

const CSS: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../../packages/theme/src/tokens.css"
);

/// The hue and colour of a line `--kira-hue-<name>-band: #rrggbb;`. Grey's band is a `var()`: it
/// is no identity hue.
fn band(line: &str) -> Option<(&str, [u8; 3])> {
    let (name, value) = line
        .trim()
        .strip_prefix("--kira-hue-")?
        .split_once("-band:")?;
    let hex = value.trim().strip_prefix('#')?.strip_suffix(';')?;
    let channel = |at| u8::from_str_radix(hex.get(at..at + 2)?, 16).ok();
    (hex.len() == 6).then_some(())?;
    Some((name, [channel(0)?, channel(2)?, channel(4)?]))
}

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed={CSS}");
    let css = std::fs::read_to_string(CSS)?;
    let bands: Vec<_> = css.lines().filter_map(band).collect();
    let mut out = String::new();
    let count = bands.len();
    if count == 0 {
        return Err("tokens.css holds no hue band".into());
    }
    writeln!(
        out,
        "/// The identity hues in slot order (farthest first).\npub const TASK_HUES: [&str; {count}] = ["
    )?;
    for (name, _) in &bands {
        writeln!(out, "    {name:?},")?;
    }
    writeln!(out, "];\nconst TASK_BANDS: [[u8; 3]; {count}] = [")?;
    for (_, channels) in &bands {
        writeln!(out, "    {channels:?},")?;
    }
    writeln!(out, "];")?;
    let directory = PathBuf::from(std::env::var("OUT_DIR")?);
    std::fs::write(directory.join("hues.rs"), out)?;
    Ok(())
}
