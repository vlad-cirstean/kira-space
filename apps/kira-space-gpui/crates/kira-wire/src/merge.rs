//! Joins the method lists of the two halves at compile time.

/// `a` and `b`, both sorted, as one sorted list. A name in both fails the build.
pub(crate) const fn sorted<const N: usize>(
    a: &[&'static str],
    b: &[&'static str],
) -> [&'static str; N] {
    let mut out = [""; N];
    let (mut i, mut j) = (0, 0);
    while i + j < N {
        let first = if i == a.len() {
            false
        } else if j == b.len() {
            true
        } else {
            less(a[i], b[j])
        };
        if first {
            out[i + j] = a[i];
            i += 1;
        } else {
            out[i + j] = b[j];
            j += 1;
        }
        let at = i + j - 1;
        assert!(
            at == 0 || less(out[at - 1], out[at]),
            "a method list is unsorted or repeats a name"
        );
    }
    out
}

const fn less(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let mut i = 0;
    while i < a.len() && i < b.len() {
        if a[i] != b[i] {
            return a[i] < b[i];
        }
        i += 1;
    }
    a.len() < b.len()
}
