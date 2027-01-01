//! How the Go encoder writes a field: `omitempty` skips a zero value, and a list or byte string
//! without it is `null` when empty.

/// Writes `Debug` for a type that carries environments, file content or output, so that printing it
/// or a `Message` holding it shows none of them: the first fields as they are, the `names` lists as
/// variable names, the `len` fields as a length. Any other field is left out.
macro_rules! shown {
    (
        $type:ident { $($plain:ident),* }
        $(names { $($names:ident),+ })?
        $(len { $($len:ident),+ })?
    ) => {
        impl std::fmt::Debug for $type {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.debug_struct(stringify!($type))
                    $(.field(stringify!($plain), &self.$plain))*
                    $($(.field(stringify!($names), &$crate::wire::Names(&self.$names)))+)?
                    $($(.field(concat!(stringify!($len), "_len"), &self.$len.len()))+)?
                    .finish_non_exhaustive()
            }
        }
    };
}
pub(crate) use shown;

/// The names of `NAME=value` entries; an entry without `=` may be a value, so it prints as `?`.
pub(crate) struct Names<'a>(pub(crate) &'a [String]);

impl std::fmt::Debug for Names<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let name = |entry: &'_ String| -> String {
            entry
                .split_once('=')
                .map_or("?", |(name, _)| name)
                .to_owned()
        };
        f.debug_list().entries(self.0.iter().map(name)).finish()
    }
}

pub(crate) fn is_zero<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

pub(crate) mod nil_list {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub(crate) fn serialize<T: Serialize, S: Serializer>(
        list: &[T],
        to: S,
    ) -> Result<S::Ok, S::Error> {
        (!list.is_empty()).then_some(list).serialize(to)
    }

    pub(crate) fn deserialize<'de, T: Deserialize<'de>, D: Deserializer<'de>>(
        from: D,
    ) -> Result<Vec<T>, D::Error> {
        Option::deserialize(from).map(Option::unwrap_or_default)
    }
}

pub(crate) mod nil_bytes {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use serde_bytes::{ByteBuf, Bytes};

    pub(crate) fn serialize<S: Serializer>(bytes: &[u8], to: S) -> Result<S::Ok, S::Error> {
        (!bytes.is_empty()).then(|| Bytes::new(bytes)).serialize(to)
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<u8>, D::Error> {
        Option::<ByteBuf>::deserialize(from)
            .map(|bytes| bytes.map(ByteBuf::into_vec).unwrap_or_default())
    }
}
