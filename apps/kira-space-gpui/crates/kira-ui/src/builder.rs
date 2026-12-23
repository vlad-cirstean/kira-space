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
