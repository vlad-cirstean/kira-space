//! Builder setters from a field list. `val` takes the type, `opt` the type for an `Option` field,
//! `text` and `opt_text` an `impl Into<SharedString>`, `cb` a window callback.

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

pub(crate) use setters;
