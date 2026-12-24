//! The panel's toolbar, panes and popovers.

use gpui::prelude::*;
use gpui::{AnyElement, App, Context, Entity, SharedString, WeakEntity, Window, div, px, relative};
use kira_core::dialogs::context_menu::{Entry, MenuItem, RadioOption, RadioRow};
use kira_core::text::t;
use kira_core::view::overlays::OverlayRegistry;
use kira_editor::{DiffView, EditorLanguage};
use kira_i18n::Arg;
use kira_i18n::format::bytes;
use kira_i18n::messages::catalog::{common, studio, workbench};
use kira_studio::beautify::{self, Mode};
use kira_studio::celleditor::{self as cells, CellFormat, FORMAT_GROUPS, Generator, Note};
use kira_studio::glossary::{Described, describe};
use kira_ui::controls::{
    ActionButton, BadgeVariant, ButtonVariant, action_button, badge, empty_state,
};
use kira_ui::overlay::{point_popover, tooltip_card, tooltip_of};
use kira_ui::panel::{FindLabels, FindOption, find_bar};
use kira_ui::tokens::colours;
use kira_ui::{icon, mark, text};

use super::{CellPanel, PanelEvent, ReadOnly};
use crate::view::{say, say_with};

/// The largest value a page carries whole.
const CELL_CAP: f64 = 64.0 * 1024.0;

pub(super) fn note(note: &Note, cx: &App) -> String {
    t(cx, note.message, &note.params)
}

pub(super) fn reason(reason: &kira_studio::sql::Reason, cx: &App) -> SharedString {
    t(cx, reason.message, &reason.params).into()
}

fn read_only_texts(reason: ReadOnly, cx: &App) -> (SharedString, Option<SharedString>) {
    let size = [("size", Arg::from(bytes(CELL_CAP)))];
    let (label, title) = match reason {
        ReadOnly::ConnectionLost => (
            studio::CELL_EDITOR_READ_ONLY_CONNECTION_LOST_LABEL,
            Some(studio::COMMON_CONNECTION_LOST_TOOLTIP),
        ),
        ReadOnly::Masked => (
            studio::CELL_EDITOR_READ_ONLY_MASKED_LABEL,
            Some(studio::CELL_EDITOR_READ_ONLY_MASKED_HINT),
        ),
        ReadOnly::Connection => (studio::COMMON_CONNECTION_READ_ONLY_TOOLTIP, None),
        ReadOnly::Truncated => (
            studio::CELL_EDITOR_READ_ONLY_TRUNCATED_LABEL,
            Some(studio::CELL_EDITOR_READ_ONLY_TRUNCATED_HINT),
        ),
        ReadOnly::Generated => (
            studio::CELL_EDITOR_READ_ONLY_GENERATED_LABEL,
            Some(studio::CELL_EDITOR_READ_ONLY_GENERATED_HINT),
        ),
        ReadOnly::PendingDelete => (
            studio::CELL_EDITOR_READ_ONLY_PENDING_DELETE_LABEL,
            Some(studio::CELL_EDITOR_READ_ONLY_PENDING_DELETE_HINT),
        ),
        ReadOnly::NoPrimaryKey => (
            studio::CELL_EDITOR_READ_ONLY_NO_PRIMARY_KEY_LABEL,
            Some(studio::GRID_NO_PRIMARY_KEY_TOOLTIP),
        ),
    };
    let title = title.map(|m| say_with(m, &size, cx).into());
    (say(label, cx), title)
}

fn type_text(data_type: &str, cx: &App) -> Option<String> {
    Some(match describe(data_type)? {
        Described::Type(message) => say(message, cx).to_string(),
        Described::Array {
            element,
            of: Some(of),
        } => {
            let description = say(of, cx);
            let args = [
                ("element", Arg::from(element.as_str())),
                ("description", Arg::from(description.trim_end_matches('.'))),
            ];
            say_with(studio::TYPE_GLOSSARY_ARRAY_OF_WITH_DESCRIPTION, &args, cx)
        }
        Described::Array { element, of: None } => {
            let args = [("element", Arg::from(element.as_str()))];
            say_with(studio::TYPE_GLOSSARY_ARRAY_OF_DESCRIPTION, &args, cx)
        }
    })
}

fn tipped(id: &'static str, tip: SharedString, content: impl IntoElement) -> AnyElement {
    div()
        .id(id)
        .flex_none()
        .tooltip(tooltip_of(tooltip_card(tip)))
        .child(content)
        .into_any_element()
}

fn auto_label(format: CellFormat, cx: &App) -> SharedString {
    let name = say(format.label(), cx);
    let args = [("format", Arg::from(name.as_ref()))];
    say_with(studio::CELL_EDITOR_FORMAT_AUTO_LABEL, &args, cx).into()
}

type Press = fn(&mut CellPanel, &mut Window, &mut Context<CellPanel>);

fn button(
    testid: &'static str,
    glyph: &'static str,
    label: SharedString,
    panel: &WeakEntity<CellPanel>,
    press: impl Fn(&mut CellPanel, &mut Window, &mut Context<CellPanel>) + 'static,
) -> ActionButton {
    let panel = panel.clone();
    action_button(testid)
        .icon(glyph)
        .variant(ButtonVariant::Toolbar)
        .name(label.clone())
        .tooltip(tooltip_card(label))
        .on_press(move |window, cx| {
            panel.update(cx, |panel, cx| press(panel, window, cx)).ok();
        })
}

impl CellPanel {
    fn status(&self, format: CellFormat, cx: &App) -> String {
        let Some(cell) = &self.cell else {
            return String::new();
        };
        if cell.value.is_none() {
            return say(studio::COMMON_NULL_VALUE_LABEL, cx).to_string();
        }
        let mut parts = vec![bytes(self.buffer.doc.len() as f64)];
        parts.extend(cells::describe_value(format, &self.buffer.doc).map(|n| note(&n, cx)));
        if cell.truncated {
            let size = [("size", Arg::from(bytes(CELL_CAP)))];
            parts.push(say_with(
                studio::CELL_EDITOR_TRUNCATED_PREFIX_STATUS,
                &size,
                cx,
            ));
        }
        parts.extend(self.buffer.failure.as_ref().map(ToString::to_string));
        parts.join(" · ")
    }

    fn formats_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let picked = self.picked(cx);
        let detected = self.guess().map(|g| note(&g.reason, cx));
        let panel = cx.entity().downgrade();
        let option = |id: String, label: SharedString, hint, format: Option<CellFormat>| {
            let panel = panel.clone();
            let handle = window.window_handle();
            let value = format.map(|f| SharedString::from(f.id()));
            RadioRow::Option(Box::new(RadioOption {
                entry: Entry {
                    id: id.into(),
                    label,
                    hint,
                    ..Entry::default()
                },
                value,
                rerun: false,
                run: std::rc::Rc::new(move |cx: &mut App| {
                    let panel = panel.clone();
                    cx.defer(move |cx| {
                        handle
                            .update(cx, |_, window, cx| {
                                panel
                                    .update(cx, |panel, cx| panel.pick(format, window, cx))
                                    .ok();
                            })
                            .ok();
                    });
                }),
            }))
        };
        let shown = self.guess().map_or(CellFormat::Text, |g| g.format);
        let auto = auto_label(shown, cx);
        let mut rows = vec![option(
            "format-auto".into(),
            auto,
            detected.map(SharedString::from),
            None,
        )];
        for group in FORMAT_GROUPS {
            rows.push(RadioRow::Separator);
            rows.extend(group.iter().map(|&format| {
                option(
                    format!("format-{}", format.id()),
                    say(format.label(), cx),
                    Some(say(format.help(), cx)),
                    Some(format),
                )
            }));
        }
        let items = vec![MenuItem::Radio {
            id: "format".into(),
            value: picked.map(|f| f.id().into()),
            items: rows,
        }];
        let at = window.mouse_position();
        let id = window.window_handle().window_id();
        if let Some(overlays) = OverlayRegistry::of(id, cx) {
            overlays
                .menu
                .update(cx, |menu, cx| menu.open_at(at, items, None, cx));
        }
    }

    fn picker_label(&self, format: CellFormat, cx: &App) -> SharedString {
        if self.picked(cx).is_some() {
            return say(format.label(), cx);
        }
        auto_label(format, cx)
    }

    fn toolbar(&self, format: CellFormat, cx: &mut Context<Self>) -> AnyElement {
        let panel = cx.entity().downgrade();
        let Some(cell) = self.cell.clone() else {
            return div().into_any_element();
        };
        let target = [
            (
                "target",
                Arg::from(format!(
                    "{}.{}",
                    cell.path.rsplit(['/', '.']).next().unwrap_or_default(),
                    cell.name
                )),
            ),
            ("row", Arg::from(cell.row as i64 + 1)),
        ];
        let mut bar = div()
            .flex()
            .flex_none()
            .items_center()
            .gap_1()
            .px_2()
            .min_h(px(28.0))
            .child(icon("symbol-string"))
            .child(mark(
                "cell-editor-target",
                text(say_with(studio::CELL_EDITOR_TARGET_LABEL, &target, cx)),
            ));
        let type_badge = badge("cell-editor-type")
            .variant(BadgeVariant::Default)
            .data_font(true)
            .label(cell.data_type.clone());
        bar = bar.child(match type_text(&cell.data_type, cx) {
            Some(help) => tipped("cell-editor-type-tip", help.into(), type_badge),
            None => type_badge.into_any_element(),
        });
        let flags = [
            (
                cell.value.is_none(),
                "cell-editor-badge-null",
                studio::COMMON_NULL_VALUE_LABEL,
            ),
            (
                cell.value.as_deref() == Some(""),
                "cell-editor-badge-empty",
                studio::CELL_EDITOR_EMPTY_STATUS,
            ),
            (
                cell.truncated,
                "cell-editor-badge-truncated",
                studio::COMMON_TRUNCATED_STATUS,
            ),
        ];
        for (_, testid, label) in flags.into_iter().filter(|(on, ..)| *on) {
            bar = bar.child(badge(testid).label(say(label, cx)));
        }
        bar = bar.child(mark("cell-editor-status", text(self.status(format, cx))));
        if let Some(problem) = self.problem(format) {
            bar = bar.child(mark(
                "cell-editor-invalid",
                div()
                    .text_color(colours::ERROR.hsla())
                    .child(text(note(&problem.note, cx))),
            ));
        }
        let picker = action_button("cell-editor-format")
            .label(self.picker_label(format, cx))
            .variant(ButtonVariant::Toolbar)
            .disabled(cell.value.is_none())
            .tooltip(tooltip_card(say(format.help(), cx)))
            .on_press({
                let panel = panel.clone();
                move |window, cx| {
                    panel
                        .update(cx, |panel, cx| panel.formats_menu(window, cx))
                        .ok();
                }
            });
        bar = bar.child(picker);
        if !self.viewer {
            bar = bar.child(self.edit_actions(format, &panel, cx));
        }
        let available = self.diff_available();
        let mut right = div().flex().flex_1().justify_end().items_center().gap_1();
        if let Some(reason) = self.read_only() {
            let (label, title) = read_only_texts(reason, cx);
            let chip = badge("cell-editor-read-only")
                .variant(BadgeVariant::Warn)
                .icon("lock")
                .label(label);
            right = right.child(match title {
                Some(title) => tipped("cell-editor-read-only-tip", title, chip),
                None => chip.into_any_element(),
            });
        }
        right = right
            .child(
                button(
                    "cell-editor-search-toggle",
                    "search",
                    say(studio::CELL_EDITOR_FIND_TOOLTIP, cx),
                    &panel,
                    |panel, window, cx| panel.toggle_find(window, cx),
                )
                .pressed(self.find.is_some()),
            )
            .child(button(
                "cell-editor-close",
                "close",
                say(common::ACTION_CLOSE_LABEL, cx),
                &panel,
                |_, _, cx| cx.emit(PanelEvent::Close),
            ));
        let diff = button(
            "cell-editor-diff-toggle",
            "diff",
            say(common::ACTION_SHOW_CHANGES_LABEL, cx),
            &panel,
            |panel, _, cx| panel.toggle_diff(cx),
        )
        .pressed(self.diff_open)
        .disabled(!available);
        bar.child(diff).child(right).into_any_element()
    }

    fn edit_actions(
        &self,
        format: CellFormat,
        panel: &WeakEntity<Self>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let editable = self.editable();
        let supported = editable && format.can_beautify();
        let staged = self.cell.as_ref().is_some_and(|c| c.original.is_some());
        let dirty = self.dirty();
        let tip = |m| {
            if format.can_beautify() {
                say(m, cx)
            } else {
                say(studio::EDIT_BUFFER_FORMAT_UNSUPPORTED_TOOLTIP, cx)
            }
        };
        let mut row = div().flex().items_center().gap_1().child(
            button(
                "cell-editor-generate",
                "sparkle",
                say(studio::CELL_EDITOR_GENERATE_TOOLTIP, cx),
                panel,
                |panel, window, cx| {
                    panel.generating = Some(window.mouse_position());
                    cx.notify();
                },
            )
            .disabled(!editable),
        );
        if dirty {
            row = row.child(mark(
                "cell-editor-modified",
                text(say(studio::EDIT_BUFFER_MODIFIED_STATUS, cx)),
            ));
        }
        let beautify = |testid, glyph, tip, mode: Mode| {
            button(testid, glyph, tip, panel, move |panel, window, cx| {
                panel.beautify(mode, window, cx)
            })
            .name(say(studio::API_COMMON_BEAUTIFY_LABEL, cx))
            .disabled(!supported)
        };
        row.child(beautify(
            "cell-editor-beautify-indented",
            "expand-all",
            tip(studio::EDIT_BUFFER_BEAUTIFY_TOOLTIP),
            Mode::Indented,
        ))
        .child(beautify(
            "cell-editor-beautify-compact",
            "collapse-all",
            tip(studio::EDIT_BUFFER_MINIFY_TOOLTIP),
            Mode::Compact,
        ))
        // Pressing it keeps the focus where it is: leaving the editor would stage what it drops.
        .child(
            div()
                .capture_any_mouse_down(|_, window, _| window.prevent_default())
                .child(
                    button(
                        "cell-editor-beautify-reset",
                        "discard",
                        say(
                            if dirty || staged {
                                studio::EDIT_BUFFER_REVERT_TOOLTIP
                            } else {
                                studio::EDIT_BUFFER_REVERTED_TOOLTIP
                            },
                            cx,
                        ),
                        panel,
                        |panel, window, cx| panel.revert(window, cx),
                    )
                    .name(say(common::REVERT_LABEL, cx))
                    .disabled(!editable || !(dirty || staged)),
                ),
        )
        .into_any_element()
    }

    fn base(&self) -> Option<Option<&String>> {
        let cell = self.cell.as_ref()?;
        Some(match &cell.original {
            Some(original) => original.as_ref(),
            None => cell.value.as_ref(),
        })
    }

    fn diff_available(&self) -> bool {
        match self.base() {
            Some(Some(base)) => self.buffer.doc != *base,
            Some(None) => self.dirty() || self.cell.as_ref().is_some_and(|c| c.value.is_some()),
            None => false,
        }
    }

    /// The loaded value against the document, both indented when every side that has a value
    /// parses.
    fn sides(&self) -> (String, String, EditorLanguage) {
        let before = self.base().flatten().cloned();
        let after = self.buffer.doc.clone();
        let format = cells::detect(&cells::DetectInput {
            text: &after,
            type_class: kira_studio::page::TypeClass::Text,
            column: "",
        })
        .first()
        .map(|g| g.format);
        let indent: Option<fn(&str) -> Option<String>> = match format {
            Some(CellFormat::Json) => Some(beautify::indent_json),
            Some(CellFormat::Xml) => {
                Some(|s| cells::beautify_for(CellFormat::Xml, s, Mode::Indented)?.ok())
            }
            _ => None,
        };
        let language = match format {
            Some(CellFormat::Json) => EditorLanguage::Json,
            _ => EditorLanguage::Text,
        };
        if let Some(indent) = indent {
            let pretty_before = before.as_deref().map_or(Some(String::new()), indent);
            if let (Some(before), Some(after)) = (pretty_before, indent(&after)) {
                return (before, after, language);
            }
        }
        (before.unwrap_or_default(), after, language)
    }

    fn diff_pane(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let (before, after, language) = self.sides();
        let kept = self
            .diff
            .as_ref()
            .filter(|(b, a, _)| *b == before && *a == after)
            .map(|(.., view)| view.clone());
        let view: Entity<DiffView> = kept.unwrap_or_else(|| {
            let (b, a) = (before.clone(), after.clone());
            let view = cx.new(|cx| DiffView::new(b, a, language, cx));
            self.diff = Some((before.clone(), after.clone(), view.clone()));
            view
        });
        let diff = mark("cell-editor-diff", div().flex_1().min_h_0().child(view))
            .data("kira-diff-original-text", before)
            .data("kira-diff-modified-text", after);
        mark(
            "cell-editor-diff-pane",
            div().flex_1().min_h_0().child(diff),
        )
        .into_any_element()
    }

    fn panes(&mut self, format: CellFormat, cx: &mut Context<Self>) -> AnyElement {
        if self.diff_open && self.diff_available() {
            return self.diff_pane(cx);
        }
        let decoded = format.is_encoded() && !format.is_timestamp();
        let encoded = div().flex_1().min_h_0().child(self.editor.clone());
        let mut main = div()
            .flex()
            .flex_col()
            .min_h_0()
            .child(mark("cell-editor-encoded", encoded));
        main = if decoded {
            main.flex_basis(relative(7.0 / 12.0))
        } else {
            main.flex_1()
        };
        let mut body = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .child(main);
        let heading = |label: SharedString| div().flex_none().px_2().child(text(label));
        if decoded {
            body = body.child(heading(say(studio::CELL_EDITOR_DECODED_LABEL, cx)));
            let pane = if cells::decode_to_text(format, &self.buffer.doc).is_some() {
                mark(
                    "cell-editor-decoded",
                    div().flex_1().min_h_0().child(self.decoded.clone()),
                )
                .into_any_element()
            } else {
                let name = say(format.label(), cx);
                let args = [("format", Arg::from(name.as_ref()))];
                let hint = say_with(studio::CELL_EDITOR_DECODED_INVALID_HINT, &args, cx);
                mark(
                    "cell-editor-decoded-empty",
                    div()
                        .flex_1()
                        .min_h_0()
                        .overflow_hidden()
                        .child(empty_state(hint).icon("warning")),
                )
                .into_any_element()
            };
            body = body.child(pane);
        } else if format.is_timestamp() {
            body = body
                .child(heading(say(studio::CELL_EDITOR_TIMESTAMP_TITLE, cx)))
                .child(self.timestamp_pane(format, cx));
        }
        body.into_any_element()
    }

    fn generate_popover(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let at = self.generating?;
        let panel = cx.entity().downgrade();
        let mut list = div().flex().flex_col();
        for generator in Generator::ALL {
            let panel = panel.clone();
            let testid = format!("cell-editor-generate-{}", generator.id());
            list = list.child(
                action_button(testid)
                    .label(say(generator.label(), cx))
                    .variant(ButtonVariant::Ghost)
                    .tooltip(tooltip_card(say(generator.hint(), cx)))
                    .on_press(move |window, cx| {
                        panel
                            .update(cx, |panel, cx| {
                                panel.generating = None;
                                panel.generate(generator, window, cx);
                            })
                            .ok();
                    }),
            );
        }
        Some(
            point_popover("cell-editor-generate-popover", at)
                .child(list)
                .on_close(move |_, cx| {
                    panel
                        .update(cx, |panel, cx| {
                            panel.generating = None;
                            cx.notify();
                        })
                        .ok();
                })
                .into_any_element(),
        )
    }

    fn find_row(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let input = self.find.as_ref()?;
        let counter = self.editor.read(cx).find_counter();
        let counter = counter
            .split_once('/')
            .map_or_else(String::new, |(value, total)| {
                let args = [("value", Arg::from(value)), ("total", Arg::from(total))];
                say_with(common::OF_TOTAL_LABEL, &args, cx)
            });
        let labels = FindLabels::new(
            say(common::ACTION_PREVIOUS_MATCH_LABEL, cx),
            say(common::ACTION_NEXT_MATCH_LABEL, cx),
            say(common::ACTION_CLOSE_SEARCH_LABEL, cx),
        )
        .toggles(
            say(workbench::SEARCH_MATCH_CASE_LABEL, cx),
            say(workbench::SEARCH_WHOLE_WORD_LABEL, cx),
            say(workbench::SEARCH_REGEX_LABEL, cx),
        );
        let panel = cx.entity().downgrade();
        let act = |press: Press| {
            let panel = panel.clone();
            move |window: &mut Window, cx: &mut App| {
                panel.update(cx, |panel, cx| press(panel, window, cx)).ok();
            }
        };
        let toggles = panel.clone();
        let bar = find_bar("http-find", input, counter, labels)
            .options(self.find_options, move |option, _, cx| {
                toggles
                    .update(cx, |panel, cx| {
                        let options = &mut panel.find_options;
                        match option {
                            FindOption::MatchCase => options.match_case ^= true,
                            FindOption::WholeWord => options.whole_word ^= true,
                            FindOption::Regex => options.regex ^= true,
                        }
                        panel.research(cx);
                    })
                    .ok();
            })
            .on_next(act(|p, _, cx| p.step(true, cx)))
            .on_previous(act(|p, _, cx| p.step(false, cx)))
            .on_close(act(|p, window, cx| p.close_find(window, cx)));
        Some(bar.into_any_element())
    }
}

impl Render for CellPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.cell.is_none() {
            return div().into_any_element();
        }
        let format = self.format(cx);
        let toolbar = self.toolbar(format, cx);
        let panes = self.panes(format, cx);
        let find = self.find_row(cx);
        let popover = self.generate_popover(cx);
        if self.time.picker.is_some() {
            self.sync_clock(window, cx);
        }
        let guess = self.guess().map_or("", |g| g.format.id());
        let formatted = match &self.buffer.formatted {
            Some((Mode::Indented, out)) if *out == self.buffer.doc => "indented",
            Some((Mode::Compact, out)) if *out == self.buffer.doc => "compact",
            _ => "none",
        };
        let body = div()
            .track_focus(&self.body)
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .capture_action(cx.listener(Self::enter))
            .capture_action(cx.listener(Self::escape))
            .child(panes);
        let root = div()
            .key_context("KiraForm")
            .on_action(cx.listener(Self::shortcut))
            .size_full()
            .flex()
            .flex_col()
            .min_h_0()
            .bg(colours::BG.hsla())
            .child(toolbar)
            .child(body)
            .children(find)
            .children(popover);
        let cell = self.cell.as_ref();
        let key = cell.map_or_else(String::new, |c| {
            format!("{}:{}:{}", self.tab_id, c.row, c.name)
        });
        let mut panel = mark("cell-editor-panel", root)
            .data("cell-key", key)
            .data("format", format.id())
            .data("detected", guess)
            .data("formatted", formatted)
            .flag("dirty", self.dirty())
            .flag("invalid", self.problem(format).is_some());
        if self.viewer {
            panel = panel.flag("read-only", true);
        }
        if let Some(reason) = self.read_only() {
            panel = panel.data("read-only-reason", reason.name());
        }
        panel.into_any_element()
    }
}

impl CellPanel {
    fn enter(
        &mut self,
        action: &gpui_component::input::Enter,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if action.secondary {
            self.stage(cx);
            cx.stop_propagation();
        }
    }

    fn escape(
        &mut self,
        _: &gpui_component::input::Escape,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.find.is_none() && self.editable() {
            self.revert(window, cx);
            cx.stop_propagation();
        }
    }

    fn shortcut(
        &mut self,
        action: &kira_core::shortcuts::Shortcut,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use kira_core::shortcuts::ShortcutId;
        if matches!(action.id, ShortcutId::FormSave | ShortcutId::FormSubmit) {
            self.stage(cx);
        } else {
            cx.propagate();
        }
    }
}
