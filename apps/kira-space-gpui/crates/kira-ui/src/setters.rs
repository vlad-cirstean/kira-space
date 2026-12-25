//! Builder setters from a field list. `val` takes the type, `opt` the type for an `Option` field,
//! `text` and `opt_text` an `impl Into<SharedString>`, `cb` a window callback.

use gpui::{AnyElement, IntoElement as _, ParentElement as _, div};

use crate::layout::grow;
use crate::scale::Width;
use crate::style::KiraStyle as _;

/// How a component sits in its row or column. A screen asks for it by `fit`, never by a wrapper;
/// widths come from the scale.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Fit {
    /// Takes the free space and may shrink below its content, as [`grow`] does.
    Grow,
    Wide(Width),
}

/// `element` in the box its `fit` asks for, and bare without one.
pub(crate) fn fitted(fit: Option<Fit>, element: AnyElement) -> AnyElement {
    match fit {
        None => element,
        Some(Fit::Grow) => grow().child(element).into_any_element(),
        Some(Fit::Wide(width)) => div().wide(width).child(element).into_any_element(),
    }
}

macro_rules! setters {
    ($ty:ty { $($(#[$doc:meta])* $name:ident: $kind:ident $(($t:ty))?),+ $(,)? }) => {
        impl $ty {
            $( setters!(@one $(#[$doc])* $name $kind $(($t))?); )+
        }
    };
    (@one $(#[$doc:meta])* $name:ident val($t:ty)) => {
        $(#[$doc])*
        #[must_use]
        pub fn $name(mut self, $name: $t) -> Self {
            self.$name = $name;
            self
        }
    };
    (@one $(#[$doc:meta])* $name:ident opt($t:ty)) => {
        $(#[$doc])*
        #[must_use]
        pub fn $name(mut self, $name: $t) -> Self {
            self.$name = Some($name);
            self
        }
    };
    (@one $(#[$doc:meta])* $name:ident text) => {
        $(#[$doc])*
        #[must_use]
        pub fn $name(mut self, $name: impl Into<gpui::SharedString>) -> Self {
            self.$name = $name.into();
            self
        }
    };
    (@one $(#[$doc:meta])* $name:ident opt_text) => {
        $(#[$doc])*
        #[must_use]
        pub fn $name(mut self, $name: impl Into<gpui::SharedString>) -> Self {
            self.$name = Some($name.into());
            self
        }
    };
    (@one $(#[$doc:meta])* $name:ident cb) => {
        $(#[$doc])*
        #[must_use]
        pub fn $name(
            mut self,
            f: impl Fn(&mut gpui::Window, &mut gpui::App) + 'static,
        ) -> Self {
            self.$name = Some(std::rc::Rc::new(f));
            self
        }
    };
}

macro_rules! fit_method {
    () => {
        /// Width or growth in the parent; see [`crate::Fit`].
        #[must_use]
        pub fn fit(mut self, fit: crate::Fit) -> Self {
            self.fit = Some(fit);
            self
        }
    };
}

pub(crate) use fit_method;
pub(crate) use setters;
