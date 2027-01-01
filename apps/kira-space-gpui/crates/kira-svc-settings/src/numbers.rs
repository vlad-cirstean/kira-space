//! A float as Go's `%v` prints it, for error texts.

pub(crate) fn go_float(value: f64) -> String {
    let magnitude = value.abs();
    if value != 0.0 && !(1e-4..1e21).contains(&magnitude) {
        let text = format!("{value:e}");
        let (digits, exponent) = text.split_once('e').unwrap_or((&text, "0"));
        let (sign, exponent) = match exponent.strip_prefix('-') {
            Some(rest) => ('-', rest),
            None => ('+', exponent),
        };
        return format!("{digits}e{sign}{exponent:0>2}");
    }
    format!("{value}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floats_as_go_prints_them() {
        for (value, text) in [
            (5.0, "5"),
            (340.5, "340.5"),
            (-1.0, "-1"),
            (0.0, "0"),
            (1e21, "1e+21"),
            (0.00001, "1e-05"),
        ] {
            assert_eq!(go_float(value), text);
        }
    }
}
