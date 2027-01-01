//! Variables of the texts: one declaration gives the struct, its JSON names, its template names and
//! its shape.

use serde::Serialize;
use serde::de::DeserializeOwned;

/// What a template may do with a value.
#[derive(Clone, Copy, Debug)]
pub enum Shape {
    Bool,
    Int,
    Str,
    List(&'static Shape),
    Record(&'static Record),
}

impl Shape {
    /// The type name a render error shows.
    pub(crate) fn type_name(&self) -> String {
        match self {
            Self::Bool => "bool".into(),
            Self::Int => "int".into(),
            Self::Str => "string".into(),
            Self::List(of) => format!("[]{}", of.type_name()),
            Self::Record(record) => record.name.into(),
        }
    }
}

#[derive(Debug)]
pub struct Record {
    pub name: &'static str,
    pub fields: &'static [FieldShape],
}

impl Record {
    pub(crate) fn field(&self, name: &str) -> Option<&'static FieldShape> {
        let fields: &'static [FieldShape] = self.fields;
        fields.iter().find(|field| field.name == name)
    }
}

#[derive(Debug)]
pub struct FieldShape {
    /// The name a template uses.
    pub name: &'static str,
    /// The name in preview variables.
    pub json: &'static str,
    pub shape: Shape,
    /// An edited text must use it.
    pub required: bool,
}

pub trait Shaped {
    const SHAPE: Shape;
}

impl Shaped for bool {
    const SHAPE: Shape = Shape::Bool;
}

impl Shaped for i64 {
    const SHAPE: Shape = Shape::Int;
}

impl Shaped for String {
    const SHAPE: Shape = Shape::Str;
}

impl<T: Shaped> Shaped for Vec<T> {
    const SHAPE: Shape = Shape::List(&T::SHAPE);
}

/// The variables type of one entry.
pub trait Vars: Shaped + Serialize + DeserializeOwned + Default + 'static {
    const RECORD: &'static Record;
}

macro_rules! vars {
    ($($(#[$meta:meta])* $name:ident {
        $($(#[$field_meta:meta])* $field:ident : $ty:ty = $go:literal, $json:literal $(, $required:ident)?;)*
    })*) => {$(
        $(#[$meta])*
        #[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
        #[serde(default, deny_unknown_fields)]
        pub struct $name {
            $($(#[$field_meta])* #[serde(rename = $json)] pub $field: $ty,)*
        }

        impl $crate::vars::Vars for $name {
            const RECORD: &'static $crate::vars::Record = &$crate::vars::Record {
                name: concat!("llmprompts.", stringify!($name)),
                fields: &[$($crate::vars::FieldShape {
                    name: $go,
                    json: $json,
                    shape: <$ty as $crate::vars::Shaped>::SHAPE,
                    required: $crate::vars::vars!(@required $($required)?),
                }),*],
            };
        }

        impl $crate::vars::Shaped for $name {
            const SHAPE: $crate::vars::Shape =
                $crate::vars::Shape::Record(<$name as $crate::vars::Vars>::RECORD);
        }
    )*};
    (@required) => { false };
    (@required required) => { true };
}

pub(crate) use vars;

/// A list that is `null` on the wire when empty, as an absent one reads.
pub(crate) mod nil_list {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub(crate) fn serialize<T: Serialize, S: Serializer>(
        list: &Vec<T>,
        to: S,
    ) -> Result<S::Ok, S::Error> {
        (!list.is_empty()).then_some(list).serialize(to)
    }

    pub(crate) fn deserialize<'de, T: Deserialize<'de>, D: Deserializer<'de>>(
        from: D,
    ) -> Result<Vec<T>, D::Error> {
        Option::<Vec<T>>::deserialize(from).map(Option::unwrap_or_default)
    }
}
