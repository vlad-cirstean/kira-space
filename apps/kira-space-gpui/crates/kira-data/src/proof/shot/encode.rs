//! SVG to PNG with the window's own faces, and the name a saved picture takes.

use std::sync::{Arc, OnceLock};

use anyhow::Context as _;
use resvg::{tiny_skia, usvg};
use unicode_normalization::UnicodeNormalization as _;

const NAME_MAX: usize = 80;

fn options() -> usvg::Options<'static> {
    static FONTS: OnceLock<Arc<usvg::fontdb::Database>> = OnceLock::new();
    let fonts = FONTS.get_or_init(|| {
        let mut fonts = usvg::fontdb::Database::new();
        fonts.load_system_fonts();
        for face in kira_ui::fonts::all() {
            fonts.load_font_data(face.into_owned());
        }
        Arc::new(fonts)
    });
    usvg::Options {
        fontdb: fonts.clone(),
        // Nothing a picture holds is read from a file.
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_data: usvg::ImageHrefResolver::default_data_resolver(),
            resolve_string: Box::new(|_, _| None),
        },
        ..usvg::Options::default()
    }
}

/// `svg`, in logical pixels, as a PNG at `scale`.
pub(super) fn png(svg: &str, (width, height): (f32, f32), scale: f32) -> anyhow::Result<Vec<u8>> {
    let tree = usvg::Tree::from_str(svg, &options())?;
    let side = |v: f32| (v * scale).round().max(1.0) as u32;
    let mut pixels =
        tiny_skia::Pixmap::new(side(width), side(height)).context("the pane has no size")?;
    let scaled = tiny_skia::Transform::from_scale(scale, scale);
    resvg::render(&tree, scaled, &mut pixels.as_mut());
    Ok(pixels.encode_png()?)
}

/// `NN-step-name.png` for the 1-based tab `pos`, zero-padded to the tab count's width: the web's
/// rule.
pub(super) fn file_name(pos: usize, total: usize, description: &str) -> String {
    let mut slug = String::new();
    let mut gap = false;
    for c in description.nfkd() {
        if c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-') {
            if gap {
                slug.push('-');
                gap = false;
            }
            slug.push(c);
        } else {
            gap = true;
        }
    }
    if gap {
        slug.push('-');
    }
    let mut slug: String = slug.trim_matches('-').chars().take(NAME_MAX).collect();
    slug.truncate(slug.trim_end_matches('-').len());
    if slug.is_empty() {
        "proof".clone_into(&mut slug);
    }
    let width = total.to_string().len().max(2);
    format!("{pos:0width$}-{slug}.png")
}
