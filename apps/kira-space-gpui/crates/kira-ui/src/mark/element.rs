use std::panic::Location;

use gpui::accesskit;
use gpui::{
    A11ySubtreeBuilder, App, Bounds, Element, ElementId, GlobalElementId, Hitbox, HitboxBehavior,
    InspectorElementId, IntoElement, LayoutId, Pixels, Role, Window,
};

use super::record::{self, Node, Scroll};
use super::{Mark, Widget};

impl<E: IntoElement> IntoElement for Mark<E> {
    type Element = Marked<E::Element>;

    fn into_element(self) -> Self::Element {
        Marked {
            mark: Mark {
                testid: self.testid,
                data: self.data,
                focus: self.focus,
                scroll: self.scroll,
                widget: self.widget,
                element: (),
            },
            inner: self.element.into_element(),
        }
    }
}

/// The recording wrapper. It takes the wrapped element's layout and accessibility, and adds one
/// hitbox that blocks nothing.
pub struct Marked<E> {
    mark: Mark<()>,
    inner: E,
}

impl<E: Element> Marked<E> {
    fn node(&self, bounds: Bounds<Pixels>, hitbox: Hitbox, window: &Window) -> Node {
        let role = self.inner.a11y_role();
        let mut info = accesskit::Node::new(role.unwrap_or(Role::GenericContainer));
        self.inner.write_a11y_info(&mut info);
        let Widget {
            disabled,
            role: widget_role,
            label,
            value,
            placeholder,
            checked: widget_checked,
            level: widget_level,
            ..
        } = &self.mark.widget;
        let clip = window.content_mask().bounds.intersect(&bounds);
        Node {
            testid: self.mark.testid.clone(),
            data: self.mark.data.clone(),
            role: widget_role.or(role),
            label: label
                .as_ref()
                .map(ToString::to_string)
                .or_else(|| info.label().map(str::to_owned)),
            value: value
                .as_ref()
                .map(ToString::to_string)
                .or_else(|| info.value().map(str::to_owned)),
            placeholder: placeholder.as_ref().map(ToString::to_string),
            selected: info.is_selected(),
            expanded: info.is_expanded(),
            level: widget_level.or(info.level()),
            checked: widget_checked.or(info.toggled()),
            disabled: *disabled,
            focused: self
                .mark
                .focus
                .as_ref()
                .is_some_and(|handle| handle.is_focused(window)),
            opacity: record::opacity(),
            bounds,
            clip: (!clip.is_empty()).then_some(clip),
            hitbox,
            scroll: self.mark.scroll.as_ref().map(|handle| {
                let (offset, max, view) = (handle.offset(), handle.max_offset(), handle.bounds());
                Scroll {
                    left: -offset.x,
                    top: -offset.y,
                    width: view.size.width + max.x,
                    height: view.size.height + max.y,
                }
            }),
            children: Vec::new(),
        }
    }
}

impl<E: Element> Element for Marked<E> {
    type RequestLayoutState = E::RequestLayoutState;
    type PrepaintState = (E::PrepaintState, Hitbox);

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
        // After the element's own hitboxes, so a child that occludes does not count as covering it.
        (inner, window.insert_hitbox(bounds, HitboxBehavior::Normal))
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
        if let Some(value) = &self.mark.widget.value {
            record::note(value);
            // A masked input draws a bullet per character.
            if self
                .mark
                .data
                .iter()
                .any(|(k, v)| k == "masked" && v == "true")
            {
                record::note(&"\u{2022}".repeat(value.chars().count()));
            }
        }
        if let Some(placeholder) = &self.mark.widget.placeholder {
            record::note(placeholder);
        }
        record::begin(self.node(bounds, prepaint.1.clone(), window));
        self.inner.paint(
            id,
            inspector_id,
            bounds,
            layout,
            &mut prepaint.0,
            window,
            cx,
        );
        record::end();
    }
}
