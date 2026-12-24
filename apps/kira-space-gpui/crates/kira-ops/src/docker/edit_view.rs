//! The Edit tab of one container: the notices, what is pending, and the two halves of the form.

use std::collections::{HashMap, HashSet};

use gpui::{
    AnyElement, App, Context, Entity, IntoElement, ParentElement as _, Render, ScrollHandle,
    Styled as _, Subscription, Window, div, px,
};
use kira_core::text::t;
use kira_i18n::messages::catalog::{common, docker};
use kira_ui::controls::{
    AlertVariant, ButtonSize, ButtonVariant, Tone, action_button, alert, skeleton, status_dot,
};
use kira_ui::mark::{mark, text};
use kira_ui::tokens::{colours, lengths};

use super::common::{icon_button, muted, section};
use super::detail::tracked_scroller;
use super::edit_diff::{Change, Errors, Mode, Section, field_errors};
use super::edit_form::{FieldId, Inputs};
use super::store::Docker;

pub(super) struct EditView {
    pub(super) store: Entity<Docker>,
    pub(super) id: String,
    shown: Section,
    pub(super) inputs: Inputs,
    /// The size fields counted in GiB; absent until first drawn.
    pub(super) gib: HashMap<&'static str, bool>,
    /// The network picked to attach.
    pub(super) attach: Option<String>,
    scroll: ScrollHandle,
    _subscription: Subscription,
}

/// What both halves of the form draw from.
#[derive(Clone, Copy)]
pub(super) struct Ctx<'a> {
    pub(super) errors: &'a Errors,
    pub(super) disabled: bool,
}

/// The "now" and "recreate" rows of what is pending.
pub(super) fn pending_summary(changes: &[Change], cx: &App) -> AnyElement {
    let groups = [
        (Mode::Now, "now", docker::EDIT_APPLIES_NOW_TITLE),
        (Mode::Recreate, "recreate", docker::EDIT_RECREATES_TITLE),
    ];
    let mut body = div().flex().flex_col().gap(px(lengths::S_3));
    for (mode, name, title) in groups {
        let rows: Vec<&Change> = changes.iter().filter(|c| c.mode == mode).collect();
        if rows.is_empty() {
            continue;
        }
        let lines = rows.into_iter().map(|c| {
            let line = t(
                cx,
                docker::EDIT_CHANGE_LABEL,
                &[
                    ("label", c.label.clone().into()),
                    ("from", c.from.clone().into()),
                    ("to", c.to.clone().into()),
                ],
            );
            mark("docker-edit-pending", div().child(text(line)))
                .data("mode", name)
                .data("field", c.field.clone())
        });
        body = body.child(section(
            t(cx, title, &[]),
            div().flex().flex_col().children(lines),
        ));
    }
    mark("docker-edit-summary", body).into_any_element()
}

fn notice(testid: &'static str, variant: AlertVariant, body: impl IntoElement) -> AnyElement {
    mark(testid, div().child(alert(variant).child(body))).into_any_element()
}

impl EditView {
    pub(super) fn new(store: Entity<Docker>, id: String, cx: &mut Context<Self>) -> Self {
        let subscription = cx.observe(&store, |_, _, cx| cx.notify());
        Self {
            store,
            id,
            shown: Section::InPlace,
            inputs: Inputs::default(),
            gib: HashMap::new(),
            attach: None,
            scroll: ScrollHandle::new(),
            _subscription: subscription,
        }
    }

    pub(super) fn typed(&mut self, field: &FieldId, typed: &str, cx: &mut Context<Self>) {
        let gib = self.in_gib(field);
        let id = self.id.clone();
        let inputs = &mut self.inputs;
        self.store.update(cx, |store, cx| {
            if let Some(draft) = store.edits.drafts.get_mut(&id) {
                field.set(draft, gib, typed);
                inputs.took(field, field.text(draft, gib));
                cx.notify();
            }
        });
        cx.notify();
    }

    pub(super) fn in_gib(&self, field: &FieldId) -> bool {
        match field {
            FieldId::Size(key) => self.gib.get(key).copied().unwrap_or(false),
            _ => false,
        }
    }

    /// Changes the draft from a control that is not a text field.
    pub(super) fn change_draft(
        &mut self,
        change: impl FnOnce(&mut super::edit_store::Draft),
        cx: &mut Context<Self>,
    ) {
        let id = self.id.clone();
        self.store.update(cx, |store, cx| {
            if let Some(draft) = store.edits.drafts.get_mut(&id) {
                change(draft);
                cx.notify();
            }
        });
    }

    fn notices(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let store = self.store.read(cx);
        let Some(draft) = store.edits.drafts.get(&self.id) else {
            return Vec::new();
        };
        let base = &draft.base;
        let mut out = Vec::new();
        if !base.managed.is_empty() {
            let orchestrator = if base.managed == "kubernetes" {
                "Kubernetes"
            } else {
                "Swarm"
            };
            let body = t(
                cx,
                docker::EDIT_MANAGED_BODY,
                &[("orchestrator", orchestrator.into())],
            );
            out.push(notice(
                "docker-edit-managed",
                AlertVariant::Warn,
                text(body),
            ));
        }
        let origin = origin_notice(&base.origin, &base.origin_name, cx);
        if let Some(origin) = origin {
            out.push(notice(
                "docker-edit-origin",
                AlertVariant::Info,
                text(origin),
            ));
        }
        if base.auto_remove {
            let body = t(cx, docker::EDIT_AUTO_REMOVE_BODY, &[]);
            out.push(notice(
                "docker-edit-autoremove",
                AlertVariant::Info,
                text(body),
            ));
        }
        if draft.stale {
            let (store, id) = (self.store.clone(), self.id.clone());
            let reload = action_button("docker-edit-reload")
                .label(t(cx, common::ACTION_REFRESH_LABEL, &[]))
                .variant(ButtonVariant::Link)
                .size(ButtonSize::Inline)
                .on_press(move |_, cx| {
                    store.update(cx, |s, cx| s.reload_edit(&id, cx));
                });
            let body = div()
                .flex()
                .items_center()
                .gap(px(lengths::S_2))
                .child(text(t(cx, docker::EDIT_STALE_BODY, &[])))
                .child(reload);
            out.push(notice("docker-edit-stale", AlertVariant::Warn, body));
        }
        if let Some(failure) = store.edits.failure.get(&self.id) {
            let mut body = failure.message.clone();
            if failure.code == "E_RECREATE_FAILED" && failure.restored {
                body = format!("{body} {}", t(cx, docker::EDIT_RESTORED_BODY, &[]));
            }
            out.push(notice("docker-edit-error", AlertVariant::Error, text(body)));
        }
        if let Some(warnings) = store.edits.warnings.get(&self.id).filter(|w| !w.is_empty()) {
            let lines = warnings.iter().map(|w| div().child(text(w.clone())));
            out.push(notice(
                "docker-edit-warnings",
                AlertVariant::Warn,
                div().flex().flex_col().children(lines),
            ));
        }
        out
    }

    fn tabs(&self, dirty: &HashSet<bool>, cx: &mut Context<Self>) -> AnyElement {
        let tabs = [
            (
                Section::InPlace,
                "docker-edit-tab-inplace",
                docker::EDIT_TAB_IN_PLACE_LABEL,
            ),
            (
                Section::Recreate,
                "docker-edit-tab-recreate",
                docker::EDIT_TAB_RECREATE_LABEL,
            ),
        ];
        let buttons = tabs.map(|(section, testid, label)| {
            let label = t(cx, label, &[]);
            let mut content = div()
                .flex()
                .items_center()
                .gap(px(lengths::S_2))
                .child(text(label.clone()));
            if dirty.contains(&(section == Section::InPlace)) {
                content = content.child(mark(
                    "docker-edit-tab-dirty",
                    div().child(status_dot(Tone::Warn, false, None)),
                ));
            }
            let weak = cx.weak_entity();
            action_button(testid)
                .name(label)
                .content(content)
                .variant(ButtonVariant::Toolbar)
                .pressed(self.shown == section)
                .on_press(move |_, cx| {
                    weak.update(cx, |this, cx| {
                        this.shown = section;
                        cx.notify();
                    })
                    .ok();
                })
        });
        let name = t(cx, docker::EDIT_MODE_ARIA, &[]);
        mark(
            "docker-edit-tabs",
            div().flex().gap(px(lengths::S_1)).children(buttons),
        )
        .data("label", name)
        .into_any_element()
    }

    /// Reset and the one action of the shown half.
    fn actions(
        &self,
        dirty: bool,
        ready: bool,
        read_only: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let in_place = self.shown == Section::InPlace;
        let section = self.shown;
        let (store, id) = (self.store.clone(), self.id.clone());
        let reset = icon_button(
            if in_place {
                "docker-edit-reset-inplace"
            } else {
                "docker-edit-reset-recreate"
            },
            "discard",
            t(cx, common::ACTION_RESET_LABEL, &[]),
        )
        .disabled(!dirty)
        .on_press(move |_, cx| {
            store.update(cx, |s, cx| {
                s.edits.reset(&id, section);
                cx.notify();
            });
        });
        let mut row = div()
            .flex()
            .items_center()
            .justify_end()
            .gap(px(lengths::S_1))
            .child(reset);
        if !read_only {
            let (store, id) = (self.store.clone(), self.id.clone());
            let applying = self.store.read(cx).edits.applying.get(&self.id) == Some(&section);
            let (testid, label) = if in_place {
                ("docker-edit-apply-now", common::ACTION_APPLY_LABEL)
            } else {
                ("docker-edit-apply-recreate", docker::EDIT_RECREATE_LABEL)
            };
            row = row.child(
                action_button(testid)
                    .label(t(cx, label, &[]))
                    .variant(ButtonVariant::DialogPrimary)
                    .size(ButtonSize::KiraLg)
                    .disabled(!ready)
                    .pending(applying)
                    .on_press(move |_, cx| {
                        store.update(cx, |s, cx| {
                            if in_place {
                                s.apply_in_place(&id, cx);
                            } else {
                                s.confirm_recreate(Some(id.clone()), cx);
                            }
                        });
                    }),
            );
        }
        row.into_any_element()
    }
}

fn origin_notice(origin: &str, name: &str, cx: &App) -> Option<String> {
    let name = ("name", name.into());
    let with_tool =
        |message, tool: &str| Some(t(cx, message, &[("tool", tool.into()), name.clone()]));
    match origin {
        "compose" => with_tool(docker::EDIT_ORIGIN_COMPOSE_BODY, "Compose"),
        "devcontainer" => Some(t(
            cx,
            docker::EDIT_ORIGIN_DEVCONTAINER_BODY,
            std::slice::from_ref(&name),
        )),
        "kind" => Some(t(
            cx,
            docker::EDIT_ORIGIN_KIND_BODY,
            std::slice::from_ref(&name),
        )),
        "testcontainers" => with_tool(docker::EDIT_ORIGIN_TESTCONTAINERS_BODY, "Testcontainers"),
        "buildx" => with_tool(docker::EDIT_ORIGIN_BUILDX_BODY, "Buildx"),
        _ => None,
    }
}

impl Render for EditView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let store = self.store.read(cx);
        let Some(draft) = store.edits.drafts.get(&self.id) else {
            let waiting = div()
                .flex()
                .flex_col()
                .gap(px(lengths::S_3))
                .child(skeleton(px(220.0), px(lengths::H_MD)))
                .child(skeleton(px(420.0), px(16.0)));
            return tracked_scroller("docker-edit", &self.scroll, waiting);
        };
        let errors = field_errors(&draft.in_place, &draft.recreate, cx);
        let changes = draft.changes(cx);
        let read_only = !draft.base.managed.is_empty();
        let applying = store.edits.applying.contains_key(&self.id);
        let has_now = draft.has_now_changes();
        let auto_remove = draft.base.auto_remove;
        let preserved = draft.base.preserved.clone();
        let dirty: HashSet<bool> = changes
            .iter()
            .map(|c| c.section == Section::InPlace)
            .collect();
        let in_place = self.shown == Section::InPlace;
        let ready = !applying
            && if in_place {
                has_now && !errors.keys().any(|k| !k.starts_with("recreate."))
            } else {
                errors.is_empty()
                    && !auto_remove
                    && changes.iter().any(|c| c.mode == Mode::Recreate)
            };
        let summary = (!changes.is_empty()).then(|| {
            section(
                t(cx, common::CHANGES_PENDING_TITLE, &[]),
                pending_summary(&changes, cx),
            )
        });
        let ctx = Ctx {
            errors: &errors,
            disabled: read_only || applying,
        };
        let notices = self.notices(cx);
        let tabs = self.tabs(&dirty, cx);
        let form = if in_place {
            let body = self.in_place_form(ctx, window, cx);
            mark("docker-edit-section-inplace", div().child(body))
        } else {
            let body = self.recreate_form(ctx, window, cx);
            let mut wrap = div().flex().flex_col().gap(px(lengths::S_3)).child(body);
            if !preserved.is_empty() {
                // The label and the engine's own words are separate runs: only one is catalog text.
                let line = div()
                    .flex()
                    .flex_wrap()
                    .gap(px(lengths::S_2))
                    .child(muted(format!(
                        "{}:",
                        t(cx, docker::EDIT_PRESERVED_LABEL, &[])
                    )))
                    .child(muted(preserved.join(", ")));
                wrap = wrap.child(mark(
                    "docker-edit-preserved",
                    div().text_color(colours::FG_MUTED.hsla()).child(line),
                ));
            }
            mark("docker-edit-section-recreate", div().child(wrap))
        };
        let actions = self.actions(dirty.contains(&in_place), ready, read_only, cx);
        let body = div()
            .flex()
            .flex_col()
            .gap(px(lengths::S_3))
            .children(notices)
            .children(summary)
            .child(tabs)
            .child(form)
            .child(actions);
        tracked_scroller("docker-edit", &self.scroll, body)
    }
}
