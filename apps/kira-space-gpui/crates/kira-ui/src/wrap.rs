//! The one element wrapper: the wrapped element's layout and accessibility, with a step of its
//! own around them.

use std::panic::Location;

use gpui::accesskit;
use gpui::{
    A11ySubtreeBuilder, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId,
    LayoutId, Pixels, Role, Window,
};

/// What [`Wrapped`] runs around the element it takes.
pub trait Around<E: Element> {
    /// State built before the element's layout.
    type Kept;
    /// State built after the element's prepaint.
    type Extra;

    fn id(&self, inner: &E) -> Option<ElementId> {
        inner.id()
    }

    /// What the element is given of the wrapper's id: an element with no id takes none.
    fn inner_id<'a>(&self, _: &E, id: Option<&'a GlobalElementId>) -> Option<&'a GlobalElementId> {
        id
    }

    fn before_layout(
        &mut self,
        inner: &mut E,
        id: Option<&GlobalElementId>,
        window: &mut Window,
    ) -> Self::Kept;

    fn prepaint(
        &mut self,
        inner: &E,
        bounds: Bounds<Pixels>,
        kept: &Self::Kept,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::Extra;

    fn before_paint(&mut self, _: &E, _: Bounds<Pixels>, _: &Self::Extra, _: &Window) {}

    fn after_paint(
        &mut self,
        bounds: Bounds<Pixels>,
        extra: &mut Self::Extra,
        window: &mut Window,
        cx: &mut App,
    );
}

/// An element with `A` run around its layout, prepaint and paint.
pub struct Wrapped<E, A> {
    pub(crate) inner: E,
    pub(crate) around: A,
}

impl<E: Element, A: Around<E> + 'static> Element for Wrapped<E, A> {
    type RequestLayoutState = (E::RequestLayoutState, A::Kept);
    type PrepaintState = (E::PrepaintState, A::Extra);

    fn id(&self) -> Option<ElementId> {
        self.around.id(&self.inner)
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        self.inner.source_location()
    }

    fn a11y_role(&self) -> Option<Role> {
        self.inner.a11y_role()
    }

    fn write_a11y_info(&self, node: &mut accesskit::Node) {
        self.inner.write_a11y_info(node);
    }

    fn a11y_synthetic_children(
        &mut self,
        prepaint: &mut Self::PrepaintState,
        builder: &mut A11ySubtreeBuilder,
    ) {
        self.inner.a11y_synthetic_children(&mut prepaint.0, builder);
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let kept = self.around.before_layout(&mut self.inner, id, window);
        let own = self.around.inner_id(&self.inner, id);
        let (layout, state) = self.inner.request_layout(own, inspector_id, window, cx);
        (layout, (state, kept))
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let own = self.around.inner_id(&self.inner, id);
        let inner = self
            .inner
            .prepaint(own, inspector_id, bounds, &mut layout.0, window, cx);
        let extra = self
            .around
            .prepaint(&self.inner, bounds, &layout.1, window, cx);
        (inner, extra)
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.around
            .before_paint(&self.inner, bounds, &prepaint.1, window);
        let own = self.around.inner_id(&self.inner, id);
        self.inner.paint(
            own,
            inspector_id,
            bounds,
            &mut layout.0,
            &mut prepaint.0,
            window,
            cx,
        );
        self.around.after_paint(bounds, &mut prepaint.1, window, cx);
    }
}
