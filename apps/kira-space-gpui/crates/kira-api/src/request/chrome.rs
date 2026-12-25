//! The widgets every request view draws the same way: its head, its bars, its menus and its frame.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Axis, Context, Div, InteractiveElement as _, IntoElement as _,
    ParentElement as _, Point, SharedString, Styled as _, WeakEntity, Window, canvas, div, px,
    relative,
};
use kira_core::commands::Commands;
use kira_core::dialogs::context_menu::{MenuItem, RadioRow};
use kira_core::shortcuts::{ShortcutId, chord};
use kira_core::text::t;
use kira_core::view::hue::{band, hue};
use kira_core::view::overlays::{open_menu, open_named_menu, open_named_menu_ending};
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, studio, workbench};
use kira_studio::environments::{
    BINDING_ACTIVE, BINDING_OFF, active_environment, environment_stem,
};
use kira_ui::controls::{
    ActionButton, AlertVariant, BadgeVariant, ButtonSize, ButtonVariant, DATA_FONT, Tone as UiTone,
    action_button, alert, badge, status_dot,
};
use kira_ui::forms::search_field;
use kira_ui::icon;
use kira_ui::mark::{mark, text};
use kira_ui::overlay::tooltip_card;
use kira_ui::panel::{SplitPane, split_panes};
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::tokens::{colours, lengths};

use super::{Draft as _, FindHost, RequestView, VarPopover, is_private, later, pressed};

const PANE_HEIGHT: f32 = 260.0;
const PANE_RANGE: (f32, f32) = (120.0, 800.0);

/// What one protocol puts in the head row.
pub(crate) struct Head<V> {
    pub prefix: &'static str,
    pub glyph: &'static str,
    pub chip: Option<AnyElement>,
    pub unresolved: Option<(usize, String)>,
    pub save: fn(&mut V, &mut Window, &mut Context<V>),
}

/// A chord and what it runs.
pub(crate) type Chord<V> = (ShortcutId, fn(&mut V, &mut Window, &mut Context<V>));

/// The protocol's parts of the frame.
pub(crate) struct Frame {
    pub testid: &'static str,
    pub response_slot: &'static str,
    pub error: &'static str,
    pub head: AnyElement,
    pub toolbar: AnyElement,
    pub pane_bar: AnyElement,
    /// The open find bar over the request.
    pub find: Option<AnyElement>,
    pub request: AnyElement,
    pub response: AnyElement,
}

const GLYPH_BOX: f32 = 16.0;
const GLYPH: f32 = 13.0;

/// The web's bordered field trigger of a menu: the value, then a chevron.
pub(crate) fn picker_trigger(id: &'static str, value: Div) -> ActionButton {
    let content = div()
        .flex()
        .flex_1()
        .items_center()
        .min_w_0()
        .gap(px(lengths::S_3))
        .child(value.flex_1().min_w_0().truncate())
        .child(
            div()
                .flex_none()
                .text_color(colours::FG_MUTED.hsla())
                .child(icon("chevron-down").size(12.0)),
        );
    action_button(id)
        .content(content)
        .variant(ButtonVariant::Field)
        .size(ButtonSize::Kira)
}

/// The box of a value chip: the web's `Badge data`.
pub(crate) fn chip_box() -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .h(px(lengths::CONTROL_H_SM))
        .px(px(lengths::S_2))
        .rounded(px(lengths::RADIUS_SM))
        .whitespace_nowrap()
        .text_scale(TextSize::Sm)
        .font_family(DATA_FONT)
}

/// A row as high as a bar.
pub(crate) fn plain_bar() -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(lengths::S_3))
        .px(px(lengths::S_4))
        .h(px(lengths::BAR_H))
}

/// The "x" that drops a chosen file or path.
pub(crate) fn remove_button(id: impl Into<SharedString>) -> ActionButton {
    action_button(id.into())
        .icon("close")
        .variant(ButtonVariant::Toolbar)
        .size(ButtonSize::KiraIcon)
}

/// An icon button of a toolbar, named by its tooltip.
pub(crate) fn tool_button(id: &'static str, icon: &'static str, label: String) -> ActionButton {
    action_button(id)
        .icon(icon)
        .label(label.clone())
        .variant(ButtonVariant::Toolbar)
        .size(ButtonSize::KiraIcon)
        .tooltip(tooltip_card(label))
}

pub(crate) trait RequestChrome: RequestView + VarPopover + FindHost {
    /// The chords of the focused view.
    fn register_keys(&mut self, keys: &[Chord<Self>], window: &mut Window, cx: &mut Context<Self>) {
        let registered = keys
            .iter()
            .map(|&(id, run)| {
                let view = cx.entity().downgrade();
                Commands::register(window, id, pressed(view, run), cx)
            })
            .collect();
        self.core_mut().keys = registered;
    }

    /// The request-wide error strip under the toolbars.
    fn error_strip(&self, testid: &'static str) -> Option<AnyElement> {
        let error = self.core().error.clone()?;
        let body = alert(AlertVariant::Error).child(text(error));
        Some(mark(testid, div().child(body)).into_any_element())
    }

    /// A press that opens `items` as a menu under the pointer.
    fn opens_menu(
        view: WeakEntity<Self>,
        items: fn(&Self, &mut Context<Self>) -> Vec<MenuItem>,
        menu: Option<&'static str>,
    ) -> impl Fn(&mut Window, &mut App) + 'static {
        move |window, cx| {
            let at = window.mouse_position();
            let Some(items) = view.update(cx, |view, cx| items(view, cx)).ok() else {
                return;
            };
            match menu {
                Some(testid) => open_named_menu(window, at, testid, items, cx),
                None => open_menu(window, at, items, cx),
            }
        }
    }

    /// A menu row picking `value`; `run` gets the view after the menu closed.
    fn choice(
        &self,
        value: String,
        testid: String,
        label: String,
        run: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> RadioRow {
        let (view, handle) = (cx.weak_entity(), self.window_of());
        let run = Rc::new(run);
        RadioRow::value(value, testid, label, None, move |cx| {
            let run = run.clone();
            later(handle, view.clone(), cx, move |view, window, cx| {
                run(view, window, cx);
            });
        })
    }

    fn environment_picker(&self, cx: &mut Context<Self>) -> AnyElement {
        let binding = self.binding(cx);
        let shown = if binding == BINDING_OFF {
            t(cx, common::OFF_STATUS, &[])
        } else {
            let id = self.display_environment(cx);
            self.environments(cx)
                .iter()
                .find(|e| e.id == id)
                .map_or_else(
                    || t(cx, common::FIELD_NO_ENVIRONMENT_OPTION, &[]),
                    |e| e.name.clone(),
                )
        };
        // The menu opens under the trigger, ending where it ends.
        let under = Rc::new(Cell::new(Point::default()));
        let (drawn, view) = (under.clone(), cx.weak_entity());
        let trigger = picker_trigger("api-environment-select", div().child(text(shown)))
            .data("value", binding)
            .on_press(move |window, cx| {
                let Ok(items) = view.update(cx, |view, cx| view.environment_menu(cx)) else {
                    return;
                };
                open_named_menu_ending(window, under.get(), "api-environment-menu", items, cx);
            });
        let bounds = canvas(move |b, _, _| drawn.set(b.bottom_right()), |_, (), _, _| {})
            .absolute()
            .size_full();
        div()
            .relative()
            .child(trigger)
            .child(bounds)
            .into_any_element()
    }

    fn environment_menu(&self, cx: &mut Context<Self>) -> Vec<MenuItem> {
        let weak = cx.weak_entity();
        let choose = |view: &mut Self, binding: String, cx: &mut Context<Self>| {
            let (handle, weak) = (view.window_of(), cx.weak_entity());
            later(handle, weak, cx, |view, window, cx| {
                view.select_binding(binding, window, cx);
            });
        };
        let radio = |testid: &'static str, value: &str, label: &str, swatch| {
            crate::environments::radio(testid, value, label, swatch, &weak, choose)
        };
        let active = match active_environment(self.environments(cx)) {
            Some(e) => t(
                cx,
                workbench::ENVIRONMENTS_PICKER_ACTIVE_OPTION,
                &[("name", e.name.as_str().into())],
            ),
            None => t(cx, workbench::ENVIRONMENTS_PICKER_NONE_ACTIVE_OPTION, &[]),
        };
        let mut rows = vec![
            radio(
                "api-environment-option-off",
                BINDING_OFF,
                &t(cx, common::OFF_STATUS, &[]),
                Some("none".to_owned()),
            ),
            radio(
                "api-environment-option-active",
                BINDING_ACTIVE,
                &active,
                Some(
                    active_environment(self.environments(cx))
                        .map_or_else(|| "none".to_owned(), |e| e.color.clone()),
                ),
            ),
        ];
        // An in-memory pick names the row; a pinned binding names the file stem.
        let in_memory = is_private(self.tab_id()) && self.binding(cx) == BINDING_ACTIVE;
        rows.extend(self.environments(cx).iter().map(|e| {
            radio(
                "api-environment-option",
                if in_memory {
                    &e.id
                } else {
                    environment_stem(e)
                },
                &e.name,
                Some(e.color.clone()),
            )
        }));
        let mut items = crate::environments::radios("environment", Some(self.binding(cx)), rows);
        let collection = Some(self.collection_id(cx)).filter(|c| !c.is_empty());
        items.extend(crate::environments::manage_items(
            self.window_of(),
            collection,
            cx,
        ));
        items
    }

    /// The title row. `prefix` names the protocol's test ids.
    fn head_row(&self, parts: Head<Self>, cx: &mut Context<Self>) -> AnyElement {
        let Head {
            prefix,
            glyph: glyph_name,
            chip,
            unresolved,
            save,
        } = parts;
        let id = |part: &str| SharedString::from(format!("{prefix}-{part}"));
        let dirty = self.dirty(cx);
        let save_off =
            is_private(self.tab_id()) || self.loading_saved(cx) || (self.bound(cx) && !dirty);
        let tint = self.environment_colour(cx).and_then(|name| {
            let (rest, _) = band(&name)?;
            Some((hue(&name)?, rest, name))
        });
        let mut head = plain_bar();
        let mut glyph = div()
            .flex()
            .flex_none()
            .justify_center()
            .items_center()
            .size(px(GLYPH_BOX))
            .text_color(colours::FG_MUTED.hsla())
            .child(icon(glyph_name).size(GLYPH));
        if let Some((colour, rest, _)) = &tint {
            head = head.bg(rest.hsla());
            glyph = glyph.text_color(colour.hsla());
        }
        head = head
            .child(glyph)
            .child(mark(
                id("request-target"),
                div().min_w_0().truncate().child(text(self.title(cx))),
            ))
            .children(chip);
        // An unbound draft has nothing to differ from: no dot, though a close still asks.
        if dirty && self.bound(cx) {
            let label = t(cx, common::STATE_UNSAVED_CHANGES_STATUS, &[]);
            head = head.child(mark(
                id("dirty"),
                div().child(status_dot(UiTone::Warn, false, Some(label.into()))),
            ));
        }
        if let Some((count, hint)) = unresolved {
            let count = [("count", Arg::from(count as i64))];
            let label = t(cx, common::UNRESOLVED_LABEL, &count);
            head = head.child(
                action_button(id("unresolved-chip"))
                    .icon("warning")
                    .label(label)
                    .variant(ButtonVariant::Toolbar)
                    .size(ButtonSize::Kira)
                    .tone(UiTone::Warn)
                    .tooltip(tooltip_card(hint))
                    .on_press(pressed(cx.weak_entity(), Self::toggle_variables_at_anchor)),
            );
        }
        if is_private(self.tab_id()) {
            head = head.child(
                badge(id("incognito-chip"))
                    .label(t(cx, studio::TABS_INCOGNITO_LABEL, &[]))
                    .variant(BadgeVariant::Info),
            );
        }
        let save_label = t(cx, common::ACTION_SAVE_LABEL, &[]);
        let save_tip = if is_private(self.tab_id()) {
            studio::API_COMMON_SAVE_INCOGNITO_TOOLTIP
        } else if self.loading_saved(cx) {
            studio::API_COMMON_SAVE_CHECKING_TOOLTIP
        } else if self.bound(cx) {
            studio::API_SAVE_REQUEST_TITLE
        } else {
            studio::API_COMMON_SAVE_TO_COLLECTION_TOOLTIP
        };
        let save_tip = t(cx, save_tip, &[]);
        head = head.child(div().flex_1()).child(
            action_button(id("save"))
                .icon("save")
                .label(save_label)
                .variant(ButtonVariant::Toolbar)
                .size(ButtonSize::Kira)
                .disabled(save_off)
                .tooltip(tooltip_card(save_tip).shortcut(chord(ShortcutId::FormSave, cx)))
                .on_press(pressed(cx.weak_entity(), save)),
        );
        let hue = tint.map_or_else(String::new, |(_, _, name)| name);
        mark("view-head", head).data("hue", hue).into_any_element()
    }

    /// Refresh and stop, the first two buttons of a send bar. `run` sends.
    fn run_buttons(
        ids: (&'static str, &'static str),
        running: bool,
        run: fn(&mut Self, &mut Window, &mut Context<Self>),
        stop: fn(&mut Self, &mut Window, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) -> [ActionButton; 2] {
        let view = cx.weak_entity();
        let refresh = t(cx, common::ACTION_REFRESH_LABEL, &[]);
        let halt = t(cx, common::ACTION_STOP_LABEL, &[]);
        [
            tool_button(ids.0, "refresh", refresh.clone())
                .tooltip(tooltip_card(refresh).shortcut(chord(ShortcutId::ViewRefresh, cx)))
                .on_press(pressed(view.clone(), run)),
            tool_button(ids.1, "debug-stop", halt)
                .disabled(!running)
                .on_press(pressed(view, stop)),
        ]
    }

    fn incognito_button(&self, id: &'static str, cx: &mut Context<Self>) -> ActionButton {
        let incognito = is_private(self.tab_id());
        let tip = if incognito {
            studio::API_COMMON_INCOGNITO_OFF_TOOLTIP
        } else {
            studio::API_COMMON_INCOGNITO_ON_TOOLTIP
        };
        tool_button(id, "eye-closed", t(cx, tip, &[]))
            .name(t(cx, studio::TABS_INCOGNITO_LABEL, &[]))
            .pressed(incognito)
            .on_press(pressed(cx.weak_entity(), |view: &mut Self, _, cx| {
                view.toggle_incognito(cx);
            }))
    }

    /// The filter and description switches of a field table.
    fn field_buttons(
        &self,
        ids: (&'static str, &'static str),
        cx: &mut Context<Self>,
    ) -> [AnyElement; 2] {
        let filter = t(cx, common::ACTION_FILTER_LABEL, &[]);
        let shown = self.core().state.field_descriptions();
        let tip = if shown {
            studio::API_COMMON_DESCRIPTIONS_HIDE_TOOLTIP
        } else {
            studio::API_COMMON_DESCRIPTIONS_SHOW_TOOLTIP
        };
        let tip = t(cx, tip, &[]);
        [
            tool_button(ids.0, "search", filter)
                .pressed(self.core().filter_open)
                .on_press(pressed(cx.weak_entity(), Self::toggle_filter))
                .into_any_element(),
            tool_button(ids.1, "note", tip)
                .pressed(shown)
                .name(t(cx, studio::API_COMMON_DESCRIPTIONS_ARIA, &[]))
                .on_press(pressed(cx.weak_entity(), |view: &mut Self, window, cx| {
                    view.change(window, cx, |state| state.toggle_descriptions());
                }))
                .into_any_element(),
        ]
    }

    /// Opens or closes the variables popover under the pane bar's button.
    fn toggle_variables_at_anchor(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let at = self.core().popover_anchor.get();
        self.toggle_variables(at, cx);
    }

    /// The filter input above a field table.
    fn filter_box(&self, id: &'static str, cx: &App) -> AnyElement {
        div()
            .flex_none()
            .p(px(lengths::S_2))
            .child(search_field(
                id,
                &self.core().filter,
                t(cx, common::ACTION_FILTER_LABEL, &[]),
                t(cx, common::ACTION_CLEAR_SEARCH_LABEL, &[]),
            ))
            .into_any_element()
    }

    /// Ends a pane bar with the variables switch and the environment picker.
    fn end_pane_bar(
        &self,
        bar: Div,
        variables: &'static str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let label = t(cx, common::MODULE_VARIABLES_LABEL, &[]);
        let button = tool_button(variables, "variable-group", label)
            .pressed(self.core().popover.is_some())
            .on_press(pressed(cx.weak_entity(), Self::toggle_variables_at_anchor));
        let anchor = self.core().popover_anchor.clone();
        let button = div().relative().child(button).child(
            canvas(
                move |b, _, _| anchor.set(b.bottom_right()),
                |_, (), _, _| {},
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        );
        bar.child(button)
            .child(div().flex_1())
            .child(self.environment_picker(cx))
            .into_any_element()
    }

    /// The head, the bars and the request over the response.
    fn request_frame(
        &mut self,
        parts: Frame,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let height = match self.core().state.pane_height() {
            h if h > 0 => h as f32,
            _ => PANE_HEIGHT,
        };
        let response = mark(
            parts.response_slot,
            div().size_full().min_h_0().child(parts.response),
        );
        let view = cx.weak_entity();
        let panes = split_panes(
            "request-split",
            Axis::Vertical,
            vec![
                SplitPane::new(parts.request)
                    // The web's splitter names its panes after itself.
                    .testid("request-splitter-pane-0")
                    .size(height)
                    .range(PANE_RANGE.0, PANE_RANGE.1)
                    .fixed()
                    .divider_label(t(cx, studio::API_COMMON_RESIZE_REQUEST_ARIA, &[]))
                    .divider_testid("request-splitter"),
                SplitPane::new(response),
            ],
        )
        .on_resize(move |sizes, window, cx| {
            let Some(top) = sizes.first().copied() else {
                return;
            };
            view.update(cx, |view, cx| {
                view.change(window, cx, |state| {
                    state.set_pane_height(top.round() as i64);
                });
            })
            .ok();
        });
        // A row measured at its narrowest would otherwise wrap a label letter by letter.
        let mut root = div()
            .whitespace_nowrap()
            .line_height(relative(1.5))
            // A form too: the request saves by its chord.
            .key_context("KiraView KiraForm")
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .bg(colours::BG.hsla())
            .child(parts.head)
            .child(parts.toolbar)
            .child(parts.pane_bar)
            .children(parts.find)
            .children(self.error_strip(parts.error))
            .child(div().flex_1().min_h_0().child(panes));
        root = root.children(self.variables_popover(window, cx));
        mark(parts.testid, root).into_any_element()
    }
}

impl<V: RequestView + VarPopover + FindHost> RequestChrome for V {}
