//! Builder methods that several widgets share, one macro each.

/// `on_select(&str)` over a field `on_select: Option<Rc<dyn Fn(&str, &mut Window, &mut App)>>`.
macro_rules! on_select_method {
    () => {
        #[must_use]
        pub fn on_select(
            mut self,
            f: impl Fn(&str, &mut gpui::Window, &mut gpui::App) + 'static,
        ) -> Self {
            self.on_select = Some(std::rc::Rc::new(f));
            self
        }
    };
}

/// `label` and `disabled` over fields `label: Option<SharedString>` and `disabled: bool`.
macro_rules! label_disabled_methods {
    () => {
        /// The name a spec finds the widget by.
        #[must_use]
        pub fn label(mut self, label: impl Into<gpui::SharedString>) -> Self {
            self.label = Some(label.into());
            self
        }

        #[must_use]
        pub fn disabled(mut self, disabled: bool) -> Self {
            self.disabled = disabled;
            self
        }
    };
}

/// One method per slot: each appends an element to a `Vec<AnyElement>` field.
macro_rules! push_methods {
    ($($(#[$doc:meta])* $name:ident => $field:ident),+ $(,)?) => {
        $(
            $(#[$doc])*
            #[must_use]
            pub fn $name(mut self, item: impl gpui::IntoElement) -> Self {
                self.$field.push(gpui::IntoElement::into_any_element(item));
                self
            }
        )+
    };
}

/// `on_press`, `focus_key` and `data` over fields `on_press: Option<Press>`,
/// `focus_key: Option<SharedString>` and `data: Vec<(SharedString, SharedString)>`.
macro_rules! press_methods {
    () => {
        #[must_use]
        pub fn on_press(
            mut self,
            press: impl Fn(&mut gpui::Window, &mut gpui::App) + 'static,
        ) -> Self {
            self.on_press = Some(std::rc::Rc::new(press));
            self
        }

        /// Keys the focus handle by `key` instead of the test id, where a test id repeats.
        #[must_use]
        pub fn focus_key(mut self, key: impl Into<gpui::SharedString>) -> Self {
            self.focus_key = Some(key.into());
            self
        }

        /// A `data-*` value a spec reads.
        #[must_use]
        pub fn data(
            mut self,
            name: impl Into<gpui::SharedString>,
            value: impl Into<gpui::SharedString>,
        ) -> Self {
            self.data.push((name.into(), value.into()));
            self
        }
    };
}
