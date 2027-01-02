//! Renders [`kira_files::filetypes`] into the bundle's Info plist.
//! `cargo run -p kira-files --example doctypes [-- --check]`: `--check` exits 1 on a difference
//! and writes nothing.

use std::path::Path;
use std::process::ExitCode;

use kira_files::filetypes::{Group, declarations, utis};
use kira_files::{Service, WriteOptions};

const PLIST: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../kira-space/build/darwin/Info.plist"
);
const BEGIN: &str = "<!-- kira:doctypes:begin -->";
const END: &str = "<!-- kira:doctypes:end -->";
const MAX_PLIST: u64 = 1 << 20;

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&#34;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// The marked block at two-tab indent, without a trailing newline.
fn render() -> String {
    let mut out = String::new();
    let mut w = |depth: usize, line: &str| {
        out.push_str(&"\t".repeat(depth));
        out.push_str(line);
        out.push('\n');
    };
    let string = |text: &str| format!("<string>{}</string>", escape(text));
    w(2, BEGIN);
    w(2, "<key>CFBundleDocumentTypes</key>");
    w(2, "<array>");
    for group in Group::ALL {
        w(3, "<dict>");
        w(4, "<key>CFBundleTypeName</key>");
        w(4, &string(group.type_name()));
        w(4, "<key>CFBundleTypeRole</key>");
        w(4, "<string>Viewer</string>");
        w(4, "<key>LSHandlerRank</key>");
        w(4, "<string>Alternate</string>");
        w(4, "<key>LSItemContentTypes</key>");
        w(4, "<array>");
        for uti in utis(group) {
            w(5, &string(uti));
        }
        w(4, "</array>");
        w(3, "</dict>");
    }
    w(2, "</array>");
    w(2, "<key>UTImportedTypeDeclarations</key>");
    w(2, "<array>");
    for declared in declarations() {
        w(3, "<dict>");
        w(4, "<key>UTTypeConformsTo</key>");
        w(4, "<array>");
        w(5, &string(declared.import.conforms_to));
        w(4, "</array>");
        w(4, "<key>UTTypeDescription</key>");
        w(4, &string(declared.import.description));
        w(4, "<key>UTTypeIdentifier</key>");
        w(4, &string(declared.uti));
        w(4, "<key>UTTypeTagSpecification</key>");
        w(4, "<dict>");
        w(5, "<key>public.filename-extension</key>");
        w(5, "<array>");
        for ext in &declared.extensions {
            w(6, &string(ext));
        }
        w(5, "</array>");
        w(4, "</dict>");
        w(3, "</dict>");
    }
    w(2, "</array>");
    out.push_str("\t\t");
    out.push_str(END);
    out
}

/// `source` with the marked block replaced, or inserted after the root dict's opening tag.
fn splice(source: &str, block: &str) -> Result<String, &'static str> {
    if let Some(begin) = source.find(BEGIN) {
        let end = source
            .find(END)
            .filter(|end| *end > begin)
            .ok_or("end marker missing or before begin marker")?;
        let start = source[..begin].rfind('\n').map_or(0, |at| at + 1);
        return Ok(format!(
            "{}{block}{}",
            &source[..start],
            &source[end + END.len()..]
        ));
    }
    const OPEN: &str = "\t<dict>\n";
    let at = source.find(OPEN).ok_or("root dict not found")? + OPEN.len();
    Ok(format!("{}{block}\n{}", &source[..at], &source[at..]))
}

fn run(check: bool) -> Result<ExitCode, String> {
    let files = Service::host();
    let path = Path::new(PLIST);
    let (bytes, _) = files.read(path, MAX_PLIST).map_err(|e| e.to_string())?;
    let source = String::from_utf8(bytes).map_err(|e| e.to_string())?;
    let out = splice(&source, &render())?;
    if out == source {
        return Ok(ExitCode::SUCCESS);
    }
    if check {
        eprintln!("doctypes: {PLIST} is out of date; run the doctypes example without --check");
        return Ok(ExitCode::from(1));
    }
    files
        .write(path, out.as_bytes(), &WriteOptions::default())
        .map_err(|e| e.to_string())?;
    Ok(ExitCode::SUCCESS)
}

fn main() -> ExitCode {
    let check = std::env::args().skip(1).any(|arg| arg == "--check");
    run(check).unwrap_or_else(|error| {
        eprintln!("doctypes: {error}");
        ExitCode::from(2)
    })
}
