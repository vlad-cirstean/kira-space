//! A row of tabs with one selected: Left, Right, Home and End move and select, as the web's.
//!
//! gpui-component's `TabBar` has no mark per tab and no key table of this crate, so the tabs reuse
//! `list::navigate`.

use std::rc::Rc;

use gpui::{
    App, ElementId, FocusHandle, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

use crate::controls::{
    BadgeVariant, DISABLED_ALPHA, Face, FaceKind, Faced as _, Tone, badge, pointer_press, segment,
};
use crate::list::{NavAction, NavRow, navigate};
use crate::mark::{Widget, mark, text};
use crate::scale::{CHIP_MAX_W, Radius, Space, TAB_GLYPH};
use crate::style::KiraStyle as _;
use crate::tokens::{colours, lengths};
use gpui::prelude::FluentBuilder as _;

#[derive(Clone, Debug)]
pub struct TabSpec {
    pub id: SharedString,
    pub label: SharedString,
    pub disabled: bool,
    /// Its own mark, else `<id>-tab` of the row.
    pub testid: Option<SharedString>,
    /// Drawn before the label.
    pub icon: Option<&'static str>,
    /// A grey count after the label.
    pub count: Option<usize>,
    /// Colours the count: errors in the tab's section.
    pub count_tone: Option<Tone>,
}

impl TabSpec {
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            disabled: false,
            testid: None,
            icon: None,
            count: None,
            count_tone: None,
        }
    }

    #[must_use]
    pub fn count(mut self, count: usize) -> Self {
        self.count = Some(count);
        self
    }

    #[must_use]
    pub fn count_tone(mut self, tone: Tone) -> Self {
        self.count_tone = Some(tone);
        self
    }

    #[must_use]
    pub fn testid(mut self, testid: impl Into<SharedString>) -> Self {
        self.testid = Some(testid.into());
        self
    }

    #[must_use]
    pub fn icon(mut self, icon: &'static str) -> Self {
        self.icon = Some(icon);
        self
    }

    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

type OnTab = Rc<dyn Fn(&str, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Tabs {
    testid: SharedString,
    tabs: Vec<TabSpec>,
    selected: SharedString,
    on_select: Option<OnTab>,
    chips: bool,
}

/// Tabs with `selected` chosen. Tabs are `<id>-tab`.
pub fn tabs(
    testid: impl Into<SharedString>,
    tabs: Vec<TabSpec>,
    selected: impl Into<SharedString>,
) -> Tabs {
    Tabs {
        testid: testid.into(),
        tabs,
        selected: selected.into(),
        on_select: None,
        chips: false,
    }
}

impl Tabs {
    on_select_method!();

    /// A window's tab strip: chips on the chrome ground, long labels cut. Without it the tabs are
    /// the web's secondary tabs, a toggle row.
    #[must_use]
    pub fn chips(mut self) -> Self {
        self.chips = true;
        self
    }
}

impl RenderOnce for Tabs {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let focus: FocusHandle = window
            .use_keyed_state(ElementId::Name(self.testid.clone()), cx, |_, cx| {
                cx.focus_handle().tab_stop(true)
            })
            .read(cx)
            .clone();
        let at = self.tabs.iter().position(|t| t.id == self.selected);
        let rows: Vec<NavRow> = self
            .tabs
            .iter()
            .map(|t| NavRow {
                disabled: t.disabled,
                ..NavRow::default()
            })
            .collect();
        let ids: Vec<SharedString> = self.tabs.iter().map(|t| t.id.clone()).collect();
        let on_select = self.on_select.clone();
        let keys = move |event: &gpui::KeyDownEvent, window: &mut Window, cx: &mut App| {
            let key = match event.keystroke.key.as_str() {
                "left" => "up",
                "right" => "down",
                other @ ("home" | "end") => other,
                _ => return,
            };
            if let NavAction::Move(to) = navigate(&rows, at, key, false)
                && let Some(f) = &on_select
            {
                f(&ids[to], window, cx);
            }
            cx.stop_propagation();
        };
        let chips = self.chips;
        let mut row = div()
            .flex()
            .items_center()
            .gap(px(lengths::S_1))
            .when(chips, |el| {
                el.h(px(lengths::TABBAR_H))
                    .px(px(lengths::S_2))
                    .overflow_hidden()
                    .bg(colours::BG_CHROME.hsla())
            });
        for tab in &self.tabs {
            let on = tab.id == self.selected;
            let (id, on_select, disabled) = (tab.id.clone(), self.on_select.clone(), tab.disabled);
            let kind = if chips {
                FaceKind::Tab
            } else {
                FaceKind::Control
            };
            let item = div().id(ElementId::Name(format!("tab-{}", tab.id).into()));
            let mut item = segment(item, kind, on, disabled, colours::FG_MUTED)
                .role(Role::Tab)
                .aria_selected(on)
                .flex_none()
                .flex()
                .items_center()
                .gap(px(lengths::S_2))
                .children(tab.icon.map(|name| crate::icon(name).size(TAB_GLYPH)))
                .child(div().min_w_0().truncate().child(text(tab.label.clone())))
                .children(tab.count.map(|count| {
                    let pill = badge(format!("{}-count", tab.id))
                        .variant(BadgeVariant::Count)
                        .attr("slot", "badge")
                        .label(count.to_string());
                    match tab.count_tone {
                        Some(tone) => pill.ink(tone.colour().hsla()),
                        None => pill,
                    }
                }));
            item = if chips {
                item.h(px(lengths::CONTROL_H_LG))
                    .max_w(px(CHIP_MAX_W))
                    .px(px(lengths::S_3))
                    .regular()
                    .framed()
                    .border_color(gpui::transparent_black())
            } else {
                item.h(px(lengths::CONTROL_H)).px(px(lengths::S_4))
            };
            if !disabled {
                item = pointer_press(item, move |_, window, cx| {
                    if let Some(f) = &on_select {
                        f(&id, window, cx);
                    }
                });
            }
            let mut marked = mark(
                tab.testid
                    .clone()
                    .unwrap_or_else(|| format!("{}-tab", self.testid).into()),
                item,
            )
            .data("tab-id", tab.id.clone())
            .selected(on)
            .flag("disabled", tab.disabled)
            .widget(Widget {
                disabled: tab.disabled,
                ..Widget::default()
            });
            if disabled {
                marked = marked.alpha(DISABLED_ALPHA);
            }
            // The web window strip names its shown chip.
            if chips {
                marked = marked.flag("active", on);
            }
            row = row.child(marked);
        }
        let row_id = ElementId::Name(format!("{}-row", self.testid).into());
        mark(
            self.testid,
            row.id(row_id).track_focus(&focus).on_key_down(keys),
        )
        .focus(&focus)
        .widget(Widget {
            role: Some(Role::TabList),
            ..Widget::default()
        })
    }
}

/// A free-standing tab drawn as a chip, the web's `tabChipVariants` on a `TabsTrigger`.
pub fn tab_chip(
    testid: &'static str,
    label: String,
    on: bool,
    press: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let body = div()
        .id(testid)
        .aria_selected(on)
        .focusable()
        .tab_stop(true)
        .pad_x(Space::S5)
        .pad_y(Space::S2)
        .round(Radius::Sm)
        .text_color(if on {
            colours::FG.hsla()
        } else {
            colours::FG_MUTED.hsla()
        })
        .face(Face::new(FaceKind::Control).selected(on))
        .role(Role::Tab)
        .on_click(move |_, window, cx| press(window, cx))
        .child(text(label.clone()));
    mark(testid, body).role(Role::Tab, label).selected(on)
}
