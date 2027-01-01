//! The colour names every store holds, as Go's `internal/palette`. Mirrors
//! `packages/theme/src/colour.ts`.

use std::sync::LazyLock;

/// The identity hues in slot order (farthest first), as `TASK_HUES` of `colour.ts`.
pub const TASK_HUES: [&str; 10] = [
    "red", "teal", "amber", "violet", "blue", "orange", "magenta", "green", "lime", "sky",
];

pub const TASK_SLOTS: usize = TASK_HUES.len();

/// Each slot's rest band, as the `--kira-hue-<name>-band` tokens of `tokens.css`.
const TASK_BAND_HEX: [&str; 10] = [
    "#3e1818", "#012926", "#271c02", "#271d3f", "#071f3a", "#3b1d04", "#311125", "#092a11",
    "#232600", "#002835",
];

/// Every storable name, sorted: none, the hues, grey and the retired olive, cyan and indigo.
const NAMES: [&str; 15] = [
    "amber", "blue", "cyan", "green", "grey", "indigo", "lime", "magenta", "none", "olive",
    "orange", "red", "sky", "teal", "violet",
];

pub fn names() -> &'static [&'static str] {
    &NAMES
}

pub fn valid(name: &str) -> bool {
    NAMES.binary_search(&name).is_ok()
}

/// A retired name as the hue it paints; any other name passes through. Config files may still
/// carry the retired ones.
pub fn normalize(name: &str) -> &str {
    match name {
        "olive" => "lime",
        "cyan" => "sky",
        "indigo" => "blue",
        other => other,
    }
}

/// The colour a repository gets by its position.
pub fn auto_repo_color(position: i64) -> &'static str {
    TASK_HUES[(position.unsigned_abs() % TASK_SLOTS as u64) as usize]
}

/// OKLab distance between two slots' rest bands, what the board paints: hue, lightness and chroma
/// together. Panics on a slot past [`TASK_SLOTS`].
pub fn slot_distance(a: usize, b: usize) -> f64 {
    static LAB: LazyLock<[[f64; 3]; 10]> = LazyLock::new(|| TASK_BAND_HEX.map(oklab));
    let (a, b) = (LAB[a], LAB[b]);
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

fn oklab(hex: &str) -> [f64; 3] {
    let channel = |at: usize| {
        let byte = u8::from_str_radix(&hex[at..at + 2], 16).unwrap_or_default();
        let f = f64::from(byte) / 255.0;
        if f <= 0.04045 {
            f / 12.92
        } else {
            ((f + 0.055) / 1.055).powf(2.4)
        }
    };
    let (r, g, b) = (channel(1), channel(3), channel(5));
    let l = (0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b).cbrt();
    let m = (0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b).cbrt();
    let s = (0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b).cbrt();
    [
        0.210_454_255_3 * l + 0.793_617_785 * m - 0.004_072_046_8 * s,
        1.977_998_495_1 * l - 2.428_592_205 * m + 0.450_593_709_9 * s,
        0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766 * s,
    ]
}
