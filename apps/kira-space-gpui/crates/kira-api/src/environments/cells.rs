//! One value cell and its editor: plain text, masked secret, inherited default or nothing.
//! Enter or blur commits, Escape cancels.

use gpui::{
    AnyElement, AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _,
    IntoElement, KeyDownEvent, ParentElement as _, SharedString, Styled as _, Subscription, Window,
    div,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::text::t;
use kira_core::view::inline_edit::applied_edit;
use kira_i18n::messages::catalog::{common, workbench};
use kira_studio::environments::matrix::{Matrix, Owner};
use kira_ui::IconSize;
use kira_ui::KiraStyle as _;
use kira_ui::Space;
use kira_ui::controls::subtle;
use kira_ui::controls::tool_button;
use kira_ui::controls::{ButtonSize, ButtonVariant, Tone, action_button};
use kira_ui::controls::{clipped_inked, clipped_tip, data_of, remark, toned, toned_of};
use kira_ui::forms::{InlineEdit, secret_input};
use kira_ui::layout::focus_cell;
use kira_ui::mark::mark;
use kira_ui::overlay::tooltip::tipped;
use kira_ui::style::{TextSize, Truncate, one_line, revealed};
use kira_ui::tokens::colours;

use super::actions;
use super::reveal::{self, Key};
use super::view::EnvironmentsView;

pub(super) const MASK: &str = "\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}";

pub(super) struct CellEdit {
    owner_id: String,
    name: String,
    field: Field,
}

enum Field {
    Plain(Entity<InlineEdit>),
    /// Not trimmed, and a blank text cancels: a saved value cannot be shown, so blank is no change.
    Secret {
        input: Entity<InputState>,
        visible: bool,
        _subscription: Subscription,
    },
}

/// Deferred: a field that cancels calls back into the view being updated.
fn settle(field: Entity<InlineEdit>, window: &mut Window, cx: &mut Context<EnvironmentsView>) {
    window.defer(cx, move |window, cx| {
        field.update(cx, |field, cx| field.commit(window, cx));
    });
}

impl EnvironmentsView {
    pub(super) fn begin_cell(
        &mut self,
        owner_id: &str,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.cell_open(owner_id, name) {
            return;
        }
        self.settle_open(window, cx);
        let matrix = self.matrix(cx);
        let Some(owner) = matrix.owner(owner_id).filter(|o| !o.broken) else {
            return;
        };
        let variable = matrix.variable(owner_id, name);
        let secret = variable.map_or(
            matrix.lock(name) == kira_studio::environments::matrix::Lock::All,
            |v| v.is_secret,
        );
        let label = t(
            cx,
            workbench::ENVIRONMENTS_VARIABLES_CELL_INPUT_ARIA,
            &[
                ("name", name.to_owned().into()),
                ("owner", owner.name.clone().into()),
            ],
        );
        let field = if secret {
            let placeholder = t(
                cx,
                workbench::ENVIRONMENTS_VARIABLES_CELL_SECRET_INPUT_PLACEHOLDER,
                &[],
            );
            let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
            input.update(cx, |state, cx| state.set_masked(true, window, cx));
            let subscription = cx.subscribe_in(
                &input,
                window,
                |this, _, event: &InputEvent, _, cx| match event {
                    InputEvent::PressEnter { .. } | InputEvent::Blur => this.commit_secret(cx),
                    InputEvent::Change => cx.notify(),
                    InputEvent::Focus => {}
                },
            );
            let focus = input.clone();
            window.defer(cx, move |window, cx| {
                focus.update(cx, |state, cx| state.focus(window, cx));
            });
            Field::Secret {
                input,
                visible: false,
                _subscription: subscription,
            }
        } else {
            let start = variable.map(|v| v.value.clone()).unwrap_or_default();
            let (owner, variable) = (owner_id.to_owned(), name.to_owned());
            let (kept_owner, kept_name) = (owner.clone(), variable.clone());
            Field::Plain(applied_edit(
                ("matrix-cell-input", label),
                &start,
                true,
                move |this, value, cx| this.commit_plain(&owner, &variable, value, cx),
                move |this, _| this.close_cell(&kept_owner, &kept_name),
                window,
                cx,
            ))
        };
        self.editing = Some(CellEdit {
            owner_id: owner_id.to_owned(),
            name: name.to_owned(),
            field,
        });
        cx.notify();
    }

    fn cell_open(&self, owner_id: &str, name: &str) -> bool {
        self.editing
            .as_ref()
            .is_some_and(|e| e.owner_id == owner_id && e.name == name)
    }

    /// Leaves a field opened since on another cell alone.
    fn close_cell(&mut self, owner_id: &str, name: &str) {
        if self.cell_open(owner_id, name) {
            self.editing = None;
        }
    }

    /// Commits the open field before another takes its place.
    pub(super) fn settle_open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.editing.as_ref().map(|e| &e.field) {
            Some(Field::Plain(inline)) => settle(inline.clone(), window, cx),
            Some(Field::Secret { .. }) => self.commit_secret(cx),
            None => {}
        }
        if let Some(field) = self.row_field() {
            settle(field, window, cx);
        }
    }

    fn commit_plain(&mut self, owner_id: &str, name: &str, value: String, cx: &mut Context<Self>) {
        self.close_cell(owner_id, name);
        cx.notify();
        let matrix = self.matrix(cx);
        let Some(owner) = matrix.owner(owner_id) else {
            return;
        };
        if value.is_empty() {
            if matrix.variable(&owner.id, name).is_some() {
                let unset = actions::edit(owner, name, "unset");
                self.apply(vec![unset], cx, |_, _| {});
            }
            return;
        }
        let mut set = actions::edit(owner, name, "set");
        set.value = Some(value);
        self.apply(vec![set], cx, |_, _| {});
    }

    /// The typed text leaves the field with this call.
    fn commit_secret(&mut self, cx: &mut Context<Self>) {
        let Some(edit) = self.editing.take() else {
            return;
        };
        cx.notify();
        let Field::Secret { input, .. } = &edit.field else {
            return;
        };
        let value = input.read(cx).value().to_string();
        let matrix = self.matrix(cx);
        let Some(owner) = matrix.owner(&edit.owner_id) else {
            return;
        };
        if value.is_empty() {
            return;
        }
        let mut set = actions::edit(owner, &edit.name, "set");
        set.secret_value = Some(value);
        self.apply(vec![set], cx, |_, _| {});
    }

    pub(super) fn paste_into(&mut self, owner_id: &str, name: &str, cx: &mut Context<Self>) {
        let Some(text) = cx
            .read_from_clipboard()
            .and_then(|item| item.text())
            .filter(|t| !t.is_empty())
        else {
            return;
        };
        let matrix = self.matrix(cx);
        let Some(owner) = matrix.owner(owner_id) else {
            return;
        };
        let secret = matrix.variable(owner_id, name).map_or(
            matrix.lock(name) == kira_studio::environments::matrix::Lock::All,
            |v| v.is_secret,
        );
        let mut set = actions::edit(owner, name, "set");
        if secret {
            set.secret_value = Some(text);
        } else {
            set.value = Some(text);
        }
        self.apply(vec![set], cx, |_, _| {});
    }

    pub(super) fn clear_cell(&mut self, owner_id: &str, name: &str, cx: &mut Context<Self>) {
        let matrix = self.matrix(cx);
        if let Some(owner) = matrix.owner(owner_id) {
            let unset = actions::edit(owner, name, "unset");
            self.apply(vec![unset], cx, |_, _| {});
        }
    }

    pub(super) fn cell(
        &mut self,
        matrix: &Matrix,
        owner: &Owner,
        name: &str,
        focus: &FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let variable = matrix.variable(&owner.id, name);
        let row_secret = matrix.lock(name) == kira_studio::environments::matrix::Lock::All;
        let inherited = matrix
            .default_owner()
            .filter(|_| owner.is_environment())
            .and_then(|d| matrix.variable(&d.id, name));
        let kind = match variable {
            Some(v) if v.is_secret => "secret",
            Some(_) => "value",
            None if row_secret => "secretEmpty",
            None if inherited.is_some() => "inherited",
            None if owner.is_environment() => "missing",
            None => "empty",
        };
        let shared = owner.is_environment() && matrix.is_shared(&owner.id, name);
        let cell_id = format!("matrix-cell-{name}-{}", owner.id);
        let mut content = div()
            .flex()
            .flex_1()
            .items_center()
            .gap_by(Space::S2)
            .min_w_0();
        let editing = self
            .editing
            .as_ref()
            .filter(|e| e.owner_id == owner.id && e.name == name);
        if let Some(edit) = editing {
            content = content.child(self.editor(edit, window, cx));
        } else {
            content = self.shown_value(
                content,
                Shown {
                    matrix,
                    owner,
                    name,
                    kind,
                    inherited,
                    broken: owner.broken,
                    focused: focus.is_focused(window),
                },
                cx,
            );
        }
        if shared && editing.is_none() {
            let robot = kira_ui::icon("hubot")
                .sized(IconSize::Xs)
                .ink(colours::FG_SUBTLE);
            content = content.child(div().flex_1()).child(tipped(
                SharedString::from(format!("{cell_id}-shared-tip")),
                "matrix-shared-tip",
                t(
                    cx,
                    workbench::ENVIRONMENTS_VARIABLES_CELL_SHARED_TOOLTIP,
                    &[],
                ),
                div(),
                robot,
            ));
        }
        let (owner_id, name_owned) = (owner.id.clone(), name.to_owned());
        let click_focus = focus.clone();
        let clickable = kind != "secret" && editing.is_none();
        let editing_here = editing.is_some();
        let cell = focus_cell(
            SharedString::from(cell_id.clone()),
            focus,
            cx.listener(move |this, _, window, cx| {
                // A click inside the open field bubbles here; moving focus would close it.
                if editing_here {
                    return;
                }
                click_focus.focus(window, cx);
                if clickable {
                    this.begin_cell(&owner_id, &name_owned, window, cx);
                }
            }),
        )
        .group(SharedString::from(cell_id.clone()))
        .child(content);
        let cell = mark(cell_id, cell).focus(focus).data("kind", kind);
        let cell = if shared {
            cell.data("shared", "true")
        } else {
            cell
        };
        cell.into_any_element()
    }

    fn editor(&self, edit: &CellEdit, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        match &edit.field {
            Field::Plain(inline) => div().flex_1().child(inline.clone()).into_any_element(),
            Field::Secret { input, visible, .. } => {
                let view = cx.entity();
                let show = *visible;
                let saved = self
                    .matrix(cx)
                    .variable(&edit.owner_id, &edit.name)
                    .is_some_and(|v| v.secret_set);
                let empty = input.read(cx).value().is_empty();
                let escape = cx.listener(|this, event: &KeyDownEvent, _, cx| {
                    if event.keystroke.key == "escape" {
                        cx.stop_propagation();
                        this.editing = None;
                        cx.notify();
                    }
                });
                div()
                    .id("matrix-cell-secret")
                    .flex_1()
                    .on_key_down(escape)
                    .child(
                        secret_input(
                            "matrix-cell-input",
                            input,
                            t(
                                cx,
                                if saved && empty {
                                    common::SECRET_NOT_REVEALABLE_TOOLTIP
                                } else {
                                    common::ACTION_SHOW_LABEL
                                },
                                &[],
                            ),
                        )
                        .visible(show)
                        .revealable(!(saved && empty))
                        .on_toggle(move |_, cx| {
                            view.update(cx, |this, cx| {
                                if let Some(CellEdit {
                                    field: Field::Secret { visible, .. },
                                    ..
                                }) = &mut this.editing
                                {
                                    *visible = !*visible;
                                }
                                cx.notify();
                            });
                        }),
                    )
                    .into_any_element()
            }
        }
    }

    fn shown_value(
        &self,
        content: gpui::Div,
        shown: Shown<'_>,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let Shown {
            matrix,
            owner,
            name,
            kind,
            inherited,
            broken,
            focused,
        } = shown;
        let cell_id = format!("matrix-cell-{name}-{}", owner.id);
        let part = |suffix: &str| SharedString::from(format!("{cell_id}-{suffix}"));
        let mono = |value: String| data_of(clipped_tip(part("value"), value));
        let variable = matrix.variable(&owner.id, name);
        let set_button = |cx: &mut Context<Self>| {
            let view = cx.entity();
            let (owner_id, name) = (owner.id.clone(), name.to_owned());
            action_button(format!("matrix-secret-set-{name}-{}", owner.id))
                .icon("warning")
                .label(t(cx, common::CONFIG_SECRETS_SET_LABEL, &[]))
                .variant(ButtonVariant::Toolbar)
                .size(ButtonSize::Kira)
                .tone(Tone::Warn)
                .disabled(broken)
                .on_press(move |window, cx| {
                    view.update(cx, |this, cx| {
                        this.begin_cell(&owner_id, &name, window, cx);
                    });
                })
        };
        match kind {
            "value" => {
                let value = variable.map(|v| v.value.clone()).unwrap_or_default();
                let overridden = !owner.is_environment() && matrix.overridden_everywhere(name);
                content.child(if overridden {
                    let line = data_of(clipped_inked(colours::FG_SUBTLE, value));
                    let hint = t(
                        cx,
                        workbench::ENVIRONMENTS_VARIABLES_CELL_OVERRIDDEN_TOOLTIP,
                        &[],
                    );
                    let id = part("overridden");
                    tipped(id, "matrix-overridden-tip", hint, div().min_w_0(), line)
                } else {
                    mono(value).into_any_element()
                })
            }
            "secret" if variable.is_some_and(|v| v.secret_set) => {
                let id = variable.map(|v| v.id.clone()).unwrap_or_default();
                let key = Key::Variable(id);
                let visible = self.revealed.is_visible(&key);
                let revealed = self.revealed.get(&key).filter(|_| visible);
                let value = match revealed {
                    Some(value) => mono(value.to_owned()).flex_1().into_any_element(),
                    // The mask never cuts short, as the web's does not.
                    None => mark(
                        "matrix-masked",
                        subtle(MASK).whitespace_nowrap().font_data(),
                    )
                    .data("slot", "masked-value")
                    .into_any_element(),
                };
                let (view, eye_key) = (cx.entity(), key);
                let mut content =
                    content
                        .child(div().flex_1().min_w_0().child(value))
                        .child(reveal::eye_button(
                            format!("matrix-reveal-{name}-{}", owner.id),
                            eye_key,
                            visible,
                            view,
                            cx,
                        ));
                if !broken {
                    let view = cx.entity();
                    let (owner_id, name_owned) = (owner.id.clone(), name.to_owned());
                    content = content.child(
                        tool_button(
                            format!("matrix-replace-{name}-{}", owner.id),
                            "edit",
                            t(
                                cx,
                                workbench::ENVIRONMENTS_VARIABLES_CELL_REPLACE_LABEL,
                                &[],
                            ),
                        )
                        .on_press(move |window, cx| {
                            view.update(cx, |this, cx| {
                                this.begin_cell(&owner_id, &name_owned, window, cx);
                            });
                        }),
                    );
                }
                content
            }
            "secret" | "secretEmpty" => {
                // The button's own padding would push its words off the values' edge.
                content.child(div().ml(-Space::S4.px()).child(set_button(cx)))
            }
            "inherited" => {
                let value = inherited.map_or_else(String::new, |v| {
                    if v.is_secret {
                        MASK.to_owned()
                    } else {
                        v.value.clone()
                    }
                });
                let collection = matrix.default_owner().map(|d| d.name.clone());
                let hint = t(
                    cx,
                    workbench::ENVIRONMENTS_VARIABLES_CELL_INHERITED_TOOLTIP,
                    &[
                        ("collection", collection.unwrap_or_default().into()),
                        ("environment", owner.name.clone().into()),
                    ],
                );
                let line = remark(Tone::Muted, single(value))
                    .min_w_0()
                    .font_data()
                    .truncated(Truncate::End);
                let id = part("inherited");
                content.child(tipped(
                    id,
                    "matrix-inherited-tip",
                    hint,
                    div().min_w_0(),
                    line,
                ))
            }
            "missing" => content
                .child(toned_of(
                    Tone::Warn,
                    kira_ui::icon("warning").sized(IconSize::Xs),
                ))
                .child(toned(Tone::Warn, t(cx, common::UNSET_STATUS, &[]))),
            _ => {
                let line = subtle(t(
                    cx,
                    workbench::ENVIRONMENTS_VARIABLES_CELL_SET_DEFAULT_PLACEHOLDER,
                    &[],
                ))
                .text_scale(TextSize::Sm);
                // Clear until the pointer is over the cell; the focused cell shows it.
                content.child(if focused {
                    line.into_any_element()
                } else {
                    revealed(line, cell_id.clone()).into_any_element()
                })
            }
        }
    }
}

/// A value on one line, as `clipped` draws it.
fn single(value: String) -> String {
    if value.contains('\n') {
        one_line(&value)
    } else {
        value
    }
}

struct Shown<'a> {
    matrix: &'a Matrix,
    owner: &'a Owner,
    name: &'a str,
    kind: &'static str,
    inherited: Option<&'a kira_wire::model::Variable>,
    broken: bool,
    focused: bool,
}
