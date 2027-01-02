//! Both halves of the registry: `generated` is the Go block's, written by `cmd/genwire`.

use super::{Decoder, rt};

mod generated;
mod plain;

type Row = (&'static str, Decoder);
type MethodRow = (&'static str, Decoder, Decoder);
type Recorded = (&'static str, &'static str, &'static str, Decoder);

const fn joined<T: Copy, const N: usize>(a: &[T], b: &[T]) -> [T; N] {
    let mut out = [a[0]; N];
    let mut i = 0;
    while i < N {
        out[i] = if i < a.len() { a[i] } else { b[i - a.len()] };
        i += 1;
    }
    out
}

macro_rules! join {
    ($name:ident: $row:ty) => {
        pub(super) const $name: &[$row] = &joined::<
            $row,
            { generated::$name.len() + plain::$name.len() },
        >(generated::$name, plain::$name);
    };
}

join!(METHODS: MethodRow);
join!(CHANNELS: Row);
join!(TYPES: Row);
join!(RECORDED: Recorded);

/// The rows of the types kept by hand, which no generator holds to the Go copy.
pub(super) const PLAIN_RECORDED: &[Recorded] = plain::RECORDED;
