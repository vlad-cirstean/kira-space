//! A row of tabs with one selected: Left, Right, Home and End move and select, as the web's.
//!
//! gpui-component's `TabBar` has no mark per tab and no key table of this crate, so the tabs reuse
//! `list::navigate`.

use std::rc::Rc;

use gpui::{
    App, ElementId, FocusHandle, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Toggled, Window,
    div, px,
};

use crate::controls::{BadgeVariant, badge};
use crate::list::{NavAction, NavRow, navigate};
use crate::mark::{Widget, mark, text};
use crate::style::{KiraStyle as _, TextSize};
use crate::tokens::{colours, lengths};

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
        }
    }

    #[must_use]
    pub fn count(mut self, count: usize) -> Self {
        self.count = Some(count);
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
    }
}

impl Tabs {
    on_select_method!();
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
        let mut row = div().flex().items_end().gap(px(lengths::S_2));
        for tab in &self.tabs {
            let on = tab.id == self.selected;
            let (id, on_select, disabled) = (tab.id.clone(), self.on_select.clone(), tab.disabled);
            let mut item = div()
                .id(ElementId::Name(format!("tab-{}", tab.id).into()))
                .role(Role::Button)
                .aria_toggled(if on { Toggled::True } else { Toggled::False })
                .px(px(lengths::S_4))
                .h(px(lengths::H_MD))
                .flex()
                .items_center()
                .text_scale(TextSize::Md)
                .border_b_2()
                .text_color(if tab.disabled {
                    colours::FG_SUBTLE.hsla()
                } else if on {
                    colours::FG.hsla()
                } else {
                    colours::FG_MUTED.hsla()
                })
                .border_color(if on {
                    colours::ACCENT.hsla()
                } else {
                    gpui::transparent_black()
                })
                .flex()
                .items_center()
                .gap(px(lengths::S_2))
                .children(tab.icon.map(crate::icon))
                .child(text(tab.label.clone()))
                .children(tab.count.map(|count| {
                    badge(format!("{}-count", tab.id))
                        .variant(BadgeVariant::Count)
                        .attr("slot", "badge")
                        .label(count.to_string())
                }));
            if !disabled {
                item = item.on_click(move |_, window, cx| {
                    if let Some(f) = &on_select {
                        f(&id, window, cx);
                    }
                });
            }
            row = row.child(
                mark(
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
                }),
            );
        }
        let row_id = ElementId::Name(format!("{}-row", self.testid).into());
        mark(
            self.testid,
            row.id(row_id)
                .track_focus(&focus)
                .on_key_down(keys)
                .border_b_1()
                .edge(),
        )
        .focus(&focus)
        .widget(Widget {
            role: Some(Role::TabList),
            ..Widget::default()
        })
    }
}
