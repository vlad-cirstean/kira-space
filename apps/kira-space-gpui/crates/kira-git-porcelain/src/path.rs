//! The git module's Unicode rules. Absolute and directory paths (repository id, roots, event
//! paths) are NFC at ingestion: they are only keys, comparands or stat operands.
//! Repository-relative file paths are never normalised: git compares their bytes.

use bstr::BString;
use unicode_normalization::UnicodeNormalization as _;

/// `path` in form C. Bytes that are no UTF-8 stay as they are.
pub fn nfc(path: &[u8]) -> BString {
    let mut out = Vec::with_capacity(path.len());
    for chunk in path.utf8_chunks() {
        let composed: String = chunk.valid().nfc().collect();
        out.extend_from_slice(composed.as_bytes());
        out.extend_from_slice(chunk.invalid());
    }
    out.into()
}

/// [`nfc`] of the shortest spelling, the form of every absolute path here.
pub fn clean_nfc(path: &[u8]) -> BString {
    nfc(&kira_base::path::clean(path))
}

/// Git bytes as wire text: one U+FFFD for each byte that is no UTF-8.
pub fn wire_text(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len());
    for chunk in bytes.utf8_chunks() {
        out.push_str(chunk.valid());
        for _ in chunk.invalid() {
            out.push(char::REPLACEMENT_CHARACTER);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nfc_composes_and_leaves_the_rest() {
        let reordered = "\u{e1}\u{327}";
        let cases: [(&str, &[u8], &[u8]); 15] = [
            (
                "latin decomposed",
                b"cafe\xcc\x81.txt",
                "caf\u{e9}.txt".as_bytes(),
            ),
            (
                "latin composed",
                "caf\u{e9}.txt".as_bytes(),
                "caf\u{e9}.txt".as_bytes(),
            ),
            (
                "hangul jamo",
                "\u{1112}\u{1161}\u{11ab}\u{1100}\u{1173}\u{11af}.md".as_bytes(),
                "\u{d55c}\u{ae00}.md".as_bytes(),
            ),
            (
                "hangul composed",
                "\u{d55c}\u{ae00}.md".as_bytes(),
                "\u{d55c}\u{ae00}.md".as_bytes(),
            ),
            ("ascii", b"internal/status.go", b"internal/status.go"),
            ("ohm sign", "\u{2126}".as_bytes(), "\u{3a9}".as_bytes()),
            (
                "ligature stays",
                "\u{fb01}".as_bytes(),
                "\u{fb01}".as_bytes(),
            ),
            (
                "cedilla first",
                "a\u{327}\u{301}".as_bytes(),
                reordered.as_bytes(),
            ),
            (
                "acute first",
                "a\u{301}\u{327}".as_bytes(),
                reordered.as_bytes(),
            ),
            ("lone ff", b"a\xffb", b"a\xffb"),
            ("truncated", b"a\xc3", b"a\xc3"),
            ("bad continuation", b"\xc3\x28", b"\xc3\x28"),
            ("surrogate", b"a\xed\xa0\x80b", b"a\xed\xa0\x80b"),
            (
                "slashes",
                "a\u{301}/b/c".as_bytes(),
                "\u{e1}/b/c".as_bytes(),
            ),
            ("nul", "a\u{301}\0b".as_bytes(), "\u{e1}\0b".as_bytes()),
        ];
        for (name, input, want) in cases {
            let got = nfc(input);
            assert_eq!(got, want, "{name}");
            assert_eq!(nfc(&got), got, "{name}: not idempotent");
        }
    }

    #[test]
    fn clean_nfc_cleans_and_composes() {
        assert_eq!(
            clean_nfc(b"/a/./b/../cafe\xcc\x81/"),
            "/a/caf\u{e9}".as_bytes()
        );
    }

    #[test]
    fn wire_text_marks_each_invalid_byte() {
        assert_eq!(wire_text(b"a\xe2\x82b"), "a\u{fffd}\u{fffd}b");
    }
}
