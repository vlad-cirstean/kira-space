//! Generates the codicon table from `@vscode/codicons`, the engine marks from `simple-icons`, and
//! `tokens` from
//! `packages/theme/src/tokens.css`. A token the app reads is a
//! constant, so a name the file lacks fails the build. A dangling `var()` fails it too.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::PathBuf;

const CSS: &str = "../../../../packages/theme/src/tokens.css";
const ROOT_MANIFEST: &str = "../../../../package.json";
const CODICONS: &str = "../../../../node_modules/@vscode/codicons";
const SETI: &str = "../../../../node_modules/seti-icons/lib";
const SIMPLE_ICONS: &str = "../../../../node_modules/simple-icons";

/// The web's engine marks drawn from `simple-icons`: the connection kind, the export and the slug.
const ENGINES: [(&str, &str, &str); 8] = [
    ("postgres", "siPostgresql", "postgresql"),
    ("mariadb", "siMariadb", "mariadb"),
    ("mysql", "siMysql", "mysql"),
    ("sqlite", "siSqlite", "sqlite"),
    ("clickhouse", "siClickhouse", "clickhouse"),
    ("mongodb", "siMongodb", "mongodb"),
    ("redis", "siRedis", "redis"),
    ("kafka", "siApachekafka", "apachekafka"),
];
/// The halo around a mark that would vanish on dark chrome.
const HALO: u32 = 0x00ec_ecec;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed={CSS}");
    let css = std::fs::read_to_string(CSS).unwrap_or_else(|e| panic!("{CSS}: {e}"));
    let tokens = parse(&kira_css::strip_comments(&css));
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
    std::fs::write(dir.join("codicons.rs"), codicons()?)?;
    std::fs::write(dir.join("seti.rs"), seti()?)?;
    std::fs::write(dir.join("engines.rs"), engine_marks()?)?;
    Ok(())
}

/// The seti-ui file icons the web draws beside a file name, from its `seti-icons` package: the
/// SVGs and the name, extension and partial-name tables that pick one.
fn seti() -> Result<String, Box<dyn std::error::Error>> {
    let read = |name: &str| {
        let path = format!("{SETI}/{name}");
        println!("cargo:rerun-if-changed={path}");
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("{path}: {e} (run `bun install`)"));
        serde_json::from_str::<serde_json::Value>(&text)
    };
    let definitions = read("definitions.json")?;
    let icons = read("icons.json")?;
    let pair = |value: &serde_json::Value| -> Option<(String, String)> {
        Some((value[0].as_str()?.to_owned(), value[1].as_str()?.to_owned()))
    };
    let mut out = String::from("static SETI_SVGS: &[(&str, &str)] = &[\n");
    let svgs: BTreeMap<&String, &serde_json::Value> =
        icons.as_object().ok_or("seti icons")?.iter().collect();
    for (name, svg) in svgs {
        let svg = svg.as_str().ok_or("seti svg")?;
        // The package's SVGs have no namespace, which the SVG renderer needs.
        let svg = if svg.contains("xmlns=") {
            svg.to_owned()
        } else {
            svg.replacen("<svg ", "<svg xmlns=\"http://www.w3.org/2000/svg\" ", 1)
        };
        writeln!(out, "    ({name:?}, {svg:?}),")?;
    }
    out.push_str("];\n");
    for (table, key) in [("SETI_FILES", "files"), ("SETI_EXTENSIONS", "extensions")] {
        writeln!(out, "static {table}: &[(&str, &str, &str)] = &[")?;
        let rows: BTreeMap<&String, &serde_json::Value> = definitions[key]
            .as_object()
            .ok_or("seti table")?
            .iter()
            .collect();
        for (name, value) in rows {
            let (icon, colour) = pair(value).ok_or("seti row")?;
            writeln!(out, "    ({name:?}, {icon:?}, {colour:?}),")?;
        }
        out.push_str("];\n");
    }
    out.push_str("static SETI_PARTIALS: &[(&str, &str, &str)] = &[\n");
    for row in definitions["partials"].as_array().ok_or("seti partials")? {
        let name = row[0].as_str().ok_or("seti partial")?;
        let (icon, colour) = pair(&row[1]).ok_or("seti partial")?;
        writeln!(out, "    ({name:?}, {icon:?}, {colour:?}),")?;
    }
    out.push_str("];\n");
    let (icon, colour) = pair(&definitions["default"]).ok_or("seti default")?;
    writeln!(
        out,
        "static SETI_DEFAULT: (&str, &str) = ({icon:?}, {colour:?});"
    )?;
    Ok(out)
}

/// Every codicon name of the web's font with its SVG, from the package version the repo pins.
fn codicons() -> Result<String, Box<dyn std::error::Error>> {
    let read = |path: &str| {
        println!("cargo:rerun-if-changed={path}");
        std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e} (run `bun install`)"))
    };
    let package = read(&format!("{CODICONS}/package.json"));
    let version = package
        .lines()
        .find_map(|line| line.trim().strip_prefix("\"version\": \""))
        .and_then(|rest| rest.split('"').next())
        .ok_or("codicons package.json has no version")?;
    assert!(
        read(ROOT_MANIFEST).contains(&format!("\"@vscode/codicons\": \"{version}\"")),
        "node_modules has @vscode/codicons {version}, not the pinned one (run `bun install`)"
    );
    // `.codicon-name:before { content: "\\ea77" }`: aliases share a code point, and one of them
    // has the file.
    let css = read(&format!("{CODICONS}/dist/codicon.css"));
    let names: Vec<(&str, &str)> = css
        .lines()
        .filter_map(|line| {
            let (name, rest) = line.strip_prefix(".codicon-")?.split_once(":before")?;
            Some((name, rest.split('"').nth(1)?))
        })
        .collect();
    let dir = std::fs::canonicalize(format!("{CODICONS}/src/icons"))?;
    let file = |name: &str| Some(dir.join(format!("{name}.svg"))).filter(|path| path.is_file());
    let mut drawn = BTreeMap::new();
    for (name, code) in &names {
        let found = file(name).or_else(|| {
            names
                .iter()
                .filter(|(_, other)| other == code)
                .find_map(|(alias, _)| file(alias))
        });
        if let Some(path) = found {
            drawn.insert(*name, path);
        }
    }
    let mut out = String::from("&[\n");
    for (name, path) in drawn {
        writeln!(out, "    ({name:?}, include_bytes!({path:?})),")?;
    }
    out.push_str("]\n");
    Ok(out)
}

/// A file of an npm package whose installed version is the one the repo pins.
fn pinned(dir: &str, name: &str) -> Result<(), Box<dyn std::error::Error>> {
    let package = watched(&format!("{dir}/package.json"));
    let version = package
        .lines()
        .find_map(|line| line.trim().strip_prefix("\"version\": \""))
        .and_then(|rest| rest.split('"').next())
        .ok_or_else(|| format!("{name} package.json has no version"))?;
    assert!(
        watched(ROOT_MANIFEST).contains(&format!("\"{name}\": \"{version}\"")),
        "node_modules has {name} {version}, not the pinned one (run `bun install`)"
    );
    Ok(())
}

fn watched(path: &str) -> String {
    println!("cargo:rerun-if-changed={path}");
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e} (run `bun install`)"))
}

/// The layers of each engine's 16 px mark, bottom first: an SVG and the colour that tints it, the
/// shapes of the web's `EngineIcon.vue`.
fn engine_marks() -> Result<String, Box<dyn std::error::Error>> {
    pinned(SIMPLE_ICONS, "simple-icons")?;
    let index = watched(&format!("{SIMPLE_ICONS}/index.mjs"));
    let svg = |body: &str| {
        format!("<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 16 16'>{body}</svg>")
    };
    let mut marks: Vec<(&str, Vec<(String, u32)>)> = Vec::new();
    for (kind, export, slug) in ENGINES {
        let drawing = watched(&format!("{SIMPLE_ICONS}/icons/{slug}.svg"));
        let path = drawing
            .split_once(" d=\"")
            .and_then(|(_, rest)| rest.split('"').next())
            .ok_or_else(|| format!("{slug}.svg has no path"))?;
        let hex = index
            .split_once(&format!("{export}={{"))
            .and_then(|(_, rest)| rest.split_once("hex:\""))
            .and_then(|(_, rest)| rest.split('"').next())
            .ok_or_else(|| format!("simple-icons has no colour for {export}"))?;
        let placed = format!("transform='translate(2,2) scale(0.5)' d='{path}'");
        let halo = format!(
            "<path {placed} fill='#000' stroke='#000' stroke-width='1.4' stroke-linejoin='round'/>"
        );
        marks.push((
            kind,
            vec![
                (svg(&halo), HALO),
                (
                    svg(&format!("<path {placed} fill='#000'/>")),
                    u32::from_str_radix(hex, 16)?,
                ),
            ],
        ));
    }
    // Amazon publishes no redistributable marks: the web's own drawings.
    const QUEUE: &str = "M6.6 3.9h7.1c.72 0 1.3.58 1.3 1.3v5.6c0 .72-.58 1.3-1.3 1.3H6.6c-.72 0-1.3-.58-1.3-1.3V5.2c0-.72.58-1.3 1.3-1.3zm.5 1.55v5.1h6.1v-5.1l-3.05 2.45z";
    const SPEED: &str = "M1.2 5.9h2.5M1.2 8.1h2.5M1.2 10.3h2.5";
    const BUCKET: &str =
        "M2.95 3.5l.9 9.25c.06.63.6 1.1 1.24 1.1h5.82c.64 0 1.18-.47 1.24-1.1l.9-9.25";
    let line = |d: &str, width: f32| {
        svg(&format!(
            "<path d='{d}' fill='none' stroke='#000' stroke-width='{width}' stroke-linecap='round'/>"
        ))
    };
    let bucket = |width: f32| {
        svg(&format!(
            "<g fill='none' stroke='#000' stroke-width='{width}' stroke-linejoin='round'>\
             <path d='{BUCKET}'/><ellipse cx='8' cy='3.4' rx='5.05' ry='1.7'/></g>"
        ))
    };
    marks.push((
        "sqs",
        vec![
            (
                svg(&format!(
                    "<path d='{QUEUE}' fill='#000' stroke='#000' stroke-width='1.4' fill-rule='evenodd'/>"
                )),
                HALO,
            ),
            (line(SPEED, 2.7), HALO),
            (svg(&format!("<path d='{QUEUE}' fill='#000' fill-rule='evenodd'/>")), 0x23_2f3e),
            (line(SPEED, 1.3), 0x23_2f3e),
        ],
    ));
    marks.push(("s3", vec![(bucket(2.6), HALO), (bucket(1.2), 0xb8_860b)]));
    let mut out = String::from("&[\n");
    for (kind, layers) in marks {
        write!(out, "    ({kind:?}, &[")?;
        for (svg, rgb) in layers {
            write!(out, "({svg:?}, 0x{rgb:06x}),")?;
        }
        out.push_str("]),\n");
    }
    out.push_str("]\n");
    Ok(out)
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
    kira_css::length(value, |base| {
        length(tokens, &resolve(tokens, base, &mut Vec::new())?)
    })
}
