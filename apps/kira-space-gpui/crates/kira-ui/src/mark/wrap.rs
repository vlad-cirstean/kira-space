use std::panic::Location;

use gpui::accesskit;
use gpui::{
    A11ySubtreeBuilder, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId,
    LayoutId, Pixels, Role, Window,
};

/// What a recording wrapper adds around an element: state built after the element's prepaint and
/// a step before and after its paint.
pub trait Around {
    type Extra;

    fn prepaint(&mut self, bounds: Bounds<Pixels>, window: &mut Window) -> Self::Extra;

    fn before_paint<E: Element>(
        &mut self,
        inner: &E,
        bounds: Bounds<Pixels>,
        extra: &Self::Extra,
        window: &Window,
    );

    fn after_paint(&mut self);
}

/// An element that takes the wrapped element's layout and accessibility and runs `A` around its
/// prepaint and paint.
pub struct Wrapped<E, A> {
    pub(super) inner: E,
    pub(super) around: A,
}

impl<E: Element, A: Around + 'static> Element for Wrapped<E, A> {
    type RequestLayoutState = E::RequestLayoutState;
    type PrepaintState = (E::PrepaintState, A::Extra);

    fn id(&self) -> Option<ElementId> {
        self.inner.id()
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
        self.inner.request_layout(id, inspector_id, window, cx)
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
        let inner = self
            .inner
            .prepaint(id, inspector_id, bounds, layout, window, cx);
        (inner, self.around.prepaint(bounds, window))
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
        self.inner.paint(
            id,
            inspector_id,
            bounds,
            layout,
            &mut prepaint.0,
            window,
            cx,
        );
        self.around.after_paint();
    }
}
