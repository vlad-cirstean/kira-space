use gpui::accesskit;
use gpui::{
    App, Bounds, Element, GlobalElementId, Hitbox, HitboxBehavior, IntoElement, Pixels, Role,
    Window, px,
};

use super::record::{self, Node, Scroll};
use super::{Mark, Widget};
use crate::wrap::{Around, Wrapped};

impl<E: IntoElement> IntoElement for Mark<E> {
    type Element = Marked<E::Element>;

    fn into_element(self) -> Self::Element {
        Wrapped {
            inner: self.element.into_element(),
            around: Mark {
                testid: self.testid,
                data: self.data,
                focus: self.focus,
                scroll: self.scroll,
                scrolled: self.scrolled,
                list: self.list,
                widget: self.widget,
                alpha: self.alpha,
                element: (),
            },
        }
    }
}

/// The recording wrapper. It adds one hitbox that blocks nothing.
pub(super) type Marked<E> = Wrapped<E, Mark<()>>;

impl Mark<()> {
    fn node<E: Element>(
        &self,
        inner: &E,
        bounds: Bounds<Pixels>,
        hitbox: Hitbox,
        window: &Window,
    ) -> Node {
        let role = inner.a11y_role();
        let mut info = accesskit::Node::new(role.unwrap_or(Role::GenericContainer));
        inner.write_a11y_info(&mut info);
        let Widget {
            disabled,
            role: widget_role,
            label,
            value,
            placeholder,
            checked: widget_checked,
            level: widget_level,
            ..
        } = &self.widget;
        // A scrolled node is seen through its viewport, which may be smaller than the node.
        let view = self
            .scroll
            .as_ref()
            .map(|handle| handle.bounds())
            .filter(|view| !view.is_empty())
            .map_or(bounds, |view| view.intersect(&bounds));
        let clip = window.content_mask().bounds.intersect(&view);
        Node {
            testid: self.testid.clone(),
            data: self.data.clone(),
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
                .focus
                .as_ref()
                .is_some_and(|handle| handle.is_focused(window)),
            focus: self.focus.clone(),
            hidden: false,
            opacity: record::opacity() * self.alpha,
            bounds,
            clip: (!clip.is_empty()).then_some(clip),
            hitbox,
            // An icon paints with the inherited colour, under any fade.
            ink: (self.testid == "icon"
                || self.testid == "lucide-icon"
                || self.data.iter().any(|(name, _)| name.as_ref() == "icon"))
            .then(|| {
                let mut colour = window.text_style().color;
                colour.a *= record::opacity();
                colour
            }),
            scroll: self
                .scroll
                .as_ref()
                .map(|handle| {
                    let (offset, max, view) =
                        (handle.offset(), handle.max_offset(), handle.bounds());
                    Scroll {
                        left: -offset.x,
                        top: -offset.y,
                        width: view.size.width + max.x,
                        height: view.size.height + max.y,
                    }
                })
                .or_else(|| {
                    self.list.as_ref().map(|list| {
                        let view = list.viewport_bounds().size;
                        Scroll {
                            left: px(0.0),
                            top: -list.scroll_px_offset_for_scrollbar().y,
                            width: view.width,
                            height: view.height + list.max_offset_for_scrollbar().y,
                        }
                    })
                })
                .or_else(|| {
                    self.scrolled.map(|at| {
                        let [left, top, width, height] = at.map(|v| px(v as f32));
                        Scroll {
                            left,
                            top,
                            width,
                            height,
                        }
                    })
                }),
            children: Vec::new(),
        }
    }
}

impl<E: Element> Around<E> for Mark<()> {
    type Kept = ();
    type Extra = Hitbox;

    fn before_layout(&mut self, _: &mut E, _: Option<&GlobalElementId>, _: &mut Window) {}

    fn prepaint(
        &mut self,
        _: &E,
        bounds: Bounds<Pixels>,
        (): &(),
        window: &mut Window,
        _: &mut App,
    ) -> Hitbox {
        // After the element's own hitboxes, so a child that occludes does not count as covering it.
        window.insert_hitbox(bounds, HitboxBehavior::Normal)
    }

    fn before_paint(
        &mut self,
        inner: &E,
        bounds: Bounds<Pixels>,
        hitbox: &Hitbox,
        window: &Window,
    ) {
        if let Some(value) = &self.widget.value {
            record::note(value);
            // A masked input draws a bullet per character.
            if self.data.iter().any(|(k, v)| k == "masked" && v == "true") {
                record::note(&"\u{2022}".repeat(value.chars().count()));
            }
        }
        if let Some(placeholder) = &self.widget.placeholder {
            record::note(placeholder);
        }
        record::begin(self.node(inner, bounds, hitbox.clone(), window));
    }

    fn after_paint(&mut self, _: Bounds<Pixels>, _: &mut Hitbox, _: &mut Window, _: &mut App) {
        record::end();
    }
}
