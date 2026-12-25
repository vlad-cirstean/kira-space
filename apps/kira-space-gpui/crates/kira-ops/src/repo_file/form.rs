//! The form over the file's model.

use gpui_component::h_flex;
use gpui_component::v_flex;
use kira_ui::controls::muted;
use kira_ui::layout::column;
use kira_ui::layout::row;
use kira_ui::layout::spacer;
use kira_ui::scale::SCRIPT_EDITOR_H;
use kira_ui::scale::Space;
use kira_ui::scale::Width;
use kira_ui::style::KiraStyle as _;
use std::rc::Rc;

use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, Styled as _,
    Window, div, px,
};
use kira_core::text::t;
use kira_i18n::messages::catalog::{common, space};
use kira_query::client;
use kira_query::error::error_text;
use kira_ui::controls::{
    ActionButton, ButtonSize, ButtonVariant, InlineKind, action_button, inline_state,
};
use kira_ui::forms::{field_legend, form_input, form_textarea, sync_placeholder};
use kira_ui::mark::{mark, text};
use kira_ui::panel::{TabSpec, tabs};
use kira_ui::tokens::colours;
use kira_wire::Json;
use kira_wire::bridge as b;

use super::RepoFile;
use super::refs::{Choices, Place, Target};
use crate::automations::{BoxHost, error_line, list_at, put, strings, text_at};

const SETUP_EXAMPLE: &str = "pnpm install";
const VERSION_EXAMPLE: &str = "curl -s https://staging.example.com/version";

/// A script leaf's tab. Switching it alone writes nothing.
pub(super) struct Mode {
    run: bool,
    /// Whether the leaf held a reference at the last draw.
    present: bool,
    /// "None" in the picker clears the reference and keeps the tab.
    keep: bool,
}

impl BoxHost for RepoFile {
    fn boxes(&mut self) -> &mut crate::automations::Boxes<Self> {
        &mut self.boxes
    }
}

fn labelled(label: String) -> gpui::Div {
    column(Space::S3)
        .gap_by(Space::S1)
        .child(div().medium().child(text(label)))
}

fn parse_targets(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

/// A row object of the list at `key`, or an empty one.
fn row_at(model: &Json, key: &str, at: usize) -> serde_json::Map<String, Json> {
    list_at(model, &[key])
        .get(at)
        .and_then(Json::as_object)
        .cloned()
        .unwrap_or_default()
}

impl RepoFile {
    fn write_at(&mut self, path: &[&str], value: Option<Json>, cx: &mut Context<Self>) {
        put(&mut self.form.model, path, value);
        self.changed(cx);
    }

    fn set_list(&mut self, key: &str, list: Vec<Json>, cx: &mut Context<Self>) {
        self.write_at(&[key], Some(Json::Array(list)), cx);
    }

    fn set_env(
        &mut self,
        at: usize,
        edit: impl FnOnce(&mut serde_json::Map<String, Json>),
        cx: &mut Context<Self>,
    ) {
        let mut row = row_at(&self.form.model, "environments", at);
        edit(&mut row);
        let mut list = list_at(&self.form.model, &["environments"]).to_vec();
        if let Some(held) = list.get_mut(at) {
            *held = Json::Object(row);
            self.set_list("environments", list, cx);
        }
    }

    /// The model holds at most one of the text and the reference: a write of either drops the
    /// other.
    fn set_prepare(&mut self, value: String, cx: &mut Context<Self>) {
        if !value.is_empty() {
            put(&mut self.form.model, &["worktree", "prepare_run"], None);
        }
        self.write_at(&["worktree", "prepare_script"], Some(Json::from(value)), cx);
    }

    pub(super) fn set_reference(
        &mut self,
        target: Target,
        next: Option<Json>,
        cx: &mut Context<Self>,
    ) {
        if next.is_none() {
            let key = mode_key(target);
            if let Some(mode) = self.modes.get_mut(&key) {
                mode.keep = true;
            }
        }
        match target {
            Target::Prepare => {
                if next.is_some() {
                    put(&mut self.form.model, &["worktree", "prepare_script"], None);
                }
                self.write_at(&["worktree", "prepare_run"], next, cx);
            }
            Target::Env(at) => self.set_env(
                at,
                |row| match next {
                    Some(reference) => {
                        row.remove("deployed_sha_script");
                        row.insert("deployed_sha_run".into(), reference);
                    }
                    None => {
                        row.remove("deployed_sha_run");
                    }
                },
                cx,
            ),
            Target::Service(at) => {
                let mut list = list_at(&self.form.model, &["services"]).to_vec();
                match next {
                    Some(reference) if at < list.len() => list[at] = reference,
                    Some(reference) => {
                        list.push(reference);
                        self.blank_service = false;
                    }
                    None if at < list.len() => {
                        list.remove(at);
                        self.blank_service = true;
                    }
                    None => return,
                }
                self.set_list("services", list, cx);
            }
        }
    }

    /// Whether the leaf shows the reference picker.
    fn run_mode(&mut self, target: Target, present: bool) -> bool {
        let mode = self.modes.entry(mode_key(target)).or_insert(Mode {
            run: present,
            present,
            keep: false,
        });
        if mode.present != present {
            mode.present = present;
            if !present && mode.keep {
                mode.keep = false;
            } else {
                mode.run = present;
            }
        }
        mode.run
    }

    fn mode_tabs(
        &self,
        testid: &'static str,
        target: Target,
        run: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let specs = vec![
            TabSpec::new("command", t(cx, common::FIELD_COMMAND_LABEL, &[]))
                .testid(format!("{testid}-mode-command")),
            TabSpec::new("run", t(cx, common::SCRIPT_LABEL, &[]))
                .testid(format!("{testid}-mode-run")),
        ];
        let weak = cx.weak_entity();
        tabs(
            format!("{testid}-mode"),
            specs,
            if run { "run" } else { "command" },
        )
        .on_select(move |id, _, cx| {
            let run = id == "run";
            weak.update(cx, |this, cx| {
                if let Some(mode) = this.modes.get_mut(&mode_key(target)) {
                    mode.run = run;
                    cx.notify();
                }
            })
            .ok();
        })
        .into_any_element()
    }

    /// The one-line input under `key`, showing `value`.
    fn input(
        &mut self,
        (key, testid): (String, &'static str),
        value: &str,
        placeholder: Option<String>,
        typed: impl Fn(&mut Self, String, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let state = self.line(&key, value, Box::new(typed), window, cx);
        if let Some(placeholder) = placeholder {
            sync_placeholder(&state, placeholder.into(), window, cx);
        }
        form_input(testid, &state)
            .font_data()
            .disabled(self.disabled())
            .into_any_element()
    }

    /// A button of the form, off while the text does not decode.
    fn button(
        &self,
        testid: &'static str,
        press: impl Fn(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> ActionButton {
        let weak = cx.weak_entity();
        action_button(testid)
            .disabled(self.disabled())
            .on_press(move |_, cx| {
                weak.update(cx, |this, cx| press(this, cx)).ok();
            })
    }

    fn remove_button(
        &self,
        testid: &'static str,
        tooltip: String,
        press: impl Fn(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> ActionButton {
        self.button(testid, press, cx)
            .label(tooltip.clone())
            .tooltip(kira_ui::overlay::tooltip_card(tooltip))
            .icon("close")
            .variant(ButtonVariant::Toolbar)
    }

    fn dialog_button(
        &self,
        testid: &'static str,
        label: String,
        press: impl Fn(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> ActionButton {
        self.button(testid, press, cx)
            .label(label)
            .variant(ButtonVariant::Dialog)
            .size(ButtonSize::KiraLg)
    }

    fn repository(&mut self, window: &mut Window, cx: &mut Context<Self>) -> gpui::Div {
        let nickname = text_at(&self.form.model, &["nickname"]);
        let input = self.input(
            ("repo-nick".into(), "repo-nick"),
            &nickname,
            None,
            |this, value, cx| this.write_at(&["nickname"], Some(Json::from(value)), cx),
            window,
            cx,
        );
        column(Space::S3)
            .child(field_legend(t(
                cx,
                space::REPO_CONFIG_REPOSITORY_LABEL,
                &[],
            )))
            .child(
                labelled(t(cx, space::REPO_CONFIG_NICKNAME_LABEL, &[]))
                    .child(div().wide(Width::W56).child(input))
                    .child(muted(t(cx, space::REPO_CONFIG_NICKNAME_DESCRIPTION, &[])))
                    .children(
                        self.error_for("/nickname")
                            .map(|e| error_line("repo-nick-error", e)),
                    ),
            )
    }

    fn prepare(&mut self, window: &mut Window, cx: &mut Context<Self>) -> gpui::Div {
        let reference = self
            .form
            .model
            .get("worktree")
            .and_then(|w| w.get("prepare_run"))
            .cloned();
        let run = self.run_mode(Target::Prepare, reference.is_some());
        let body = if run {
            self.script_ref(
                "repo-prepare",
                Target::Prepare,
                Place::Worktree,
                reference.as_ref(),
                window,
                cx,
            )
        } else {
            let value = text_at(&self.form.model, &["worktree", "prepare_script"]);
            let state = self.area(
                "repo-prepare",
                &value,
                Box::new(|this: &mut Self, value, cx| this.set_prepare(value, cx)),
                window,
                cx,
            );
            v_flex()
                .h(px(SCRIPT_EDITOR_H))
                .child(
                    form_textarea("repo-prepare", &state)
                        .fill()
                        .font_data()
                        .disabled(self.disabled()),
                )
                .into_any_element()
        };
        labelled(t(cx, space::REPO_CONFIG_PREPARE_LABEL, &[]))
            .child(self.mode_tabs("repo-prepare", Target::Prepare, run, cx))
            .child(body)
            .child(muted(t(
                cx,
                space::REPO_CONFIG_PREPARE_DESCRIPTION,
                &[("command", SETUP_EXAMPLE.into())],
            )))
            .children(
                self.error_for("/worktree/prepare_script")
                    .map(|e| error_line("repo-prepare-error", e)),
            )
    }

    fn worktrees(&mut self, window: &mut Window, cx: &mut Context<Self>) -> gpui::Div {
        let prepare = self.prepare(window, cx);
        let timeout = text_at(&self.form.model, &["worktree", "prepare_timeout"]);
        let timeout = self.input(
            ("repo-timeout".into(), "repo-timeout"),
            &timeout,
            None,
            |this, value, cx| {
                this.write_at(
                    &["worktree", "prepare_timeout"],
                    Some(Json::from(value)),
                    cx,
                );
            },
            window,
            cx,
        );
        let base = text_at(&self.form.model, &["worktree", "base_path"]);
        let placeholder = t(cx, space::REPO_CONFIG_BASE_PATH_PLACEHOLDER, &[]);
        let base = self.input(
            ("repo-base-path".into(), "repo-base-path"),
            &base,
            Some(placeholder),
            |this, value, cx| {
                this.write_at(&["worktree", "base_path"], Some(Json::from(value)), cx);
            },
            window,
            cx,
        );
        let choose = self.dialog_button(
            "repo-base-path-choose",
            t(cx, common::ACTION_CHOOSE_LABEL, &[]),
            Self::choose_base_path,
            cx,
        );
        column(Space::S3)
            .child(field_legend(t(cx, common::MODULE_WORKTREES_LABEL, &[])))
            .child(prepare)
            .child(
                labelled(t(cx, common::FIELD_TIMEOUT_LABEL, &[]))
                    .child(div().wide(Width::W24).child(timeout))
                    .children(
                        self.error_for("/worktree/prepare_timeout")
                            .map(|e| error_line("repo-timeout-error", e)),
                    ),
            )
            .child(
                labelled(t(cx, space::REPO_CONFIG_BASE_PATH_LABEL, &[]))
                    .child(
                        row(Space::S2)
                            .child(spacer().min_w_0().child(base))
                            .child(choose),
                    )
                    .child(muted(t(cx, space::REPO_CONFIG_BASE_PATH_DESCRIPTION, &[])))
                    .children(
                        self.error_for("/worktree/base_path")
                            .map(|e| error_line("repo-base-path-error", e)),
                    ),
            )
    }

    fn choose_base_path(&mut self, cx: &mut Context<Self>) {
        let title = t(cx, space::REPO_CONFIG_BASE_PATH_CHOOSE_TITLE_TITLE, &[]);
        self.error = None;
        cx.notify();
        let args = b::FilesChooseFolderArgs { title };
        let call = client::call(b::FILES_SERVICE_CHOOSE_FOLDER, (args,), cx);
        cx.spawn(async move |this, cx| {
            let result = call.wait().await;
            this.update(cx, |this, cx| match result.map(kira_core::folder::picked) {
                Ok(Some(path)) => {
                    this.write_at(&["worktree", "base_path"], Some(Json::from(path)), cx);
                }
                Ok(None) => {}
                Err(error) => {
                    this.error = Some(error_text(&error));
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn branches(&mut self, window: &mut Window, cx: &mut Context<Self>) -> gpui::Div {
        let list = strings(list_at(&self.form.model, &["integration_branches"]));
        if list != parse_targets(&self.targets) {
            self.targets = list.join(", ");
        }
        let placeholder = t(cx, space::REPO_CONFIG_TARGETS_EXAMPLE, &[]);
        let shown = self.targets.clone();
        let input = self.input(
            ("repo-targets".into(), "repo-targets"),
            &shown,
            Some(placeholder),
            |this, value, cx| {
                let list = parse_targets(&value).into_iter().map(Json::from).collect();
                this.targets = value;
                this.set_list("integration_branches", list, cx);
            },
            window,
            cx,
        );
        column(Space::S3)
            .child(field_legend(t(cx, common::MODULE_BRANCHES_LABEL, &[])))
            .child(
                labelled(t(cx, space::REPO_CONFIG_TARGETS_LABEL, &[]))
                    .child(input)
                    .child(muted(t(cx, space::REPO_CONFIG_TARGETS_DESCRIPTION, &[])))
                    .children(
                        self.error_for("/integration_branches")
                            .map(|e| error_line("repo-targets-error", e)),
                    ),
            )
    }

    fn env_row(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let env = Json::Object(row_at(&self.form.model, "environments", at));
        let name = text_at(&env, &["name"]);
        let placeholder = t(cx, space::REPO_ENV_NAME_EXAMPLE, &[]);
        let name = self.input(
            (format!("repo-env-name-{at}"), "repo-env-name"),
            &name,
            Some(placeholder),
            move |this, value, cx| {
                this.set_env(
                    at,
                    |row| {
                        row.insert("name".into(), Json::from(value));
                    },
                    cx,
                );
            },
            window,
            cx,
        );
        let reference = env.get("deployed_sha_run").cloned();
        let target = Target::Env(at);
        let run = self.run_mode(target, reference.is_some());
        let script = if run {
            self.script_ref(
                "repo-env-script",
                target,
                Place::Repo,
                reference.as_ref(),
                window,
                cx,
            )
        } else {
            let value = text_at(&env, &["deployed_sha_script"]);
            let placeholder = t(cx, space::REPO_ENV_SCRIPT_EXAMPLE, &[]);
            self.input(
                (format!("repo-env-script-{at}"), "repo-env-script"),
                &value,
                Some(placeholder),
                move |this, value, cx| {
                    this.set_env(
                        at,
                        |row| {
                            if value.is_empty() {
                                row.remove("deployed_sha_script");
                            } else {
                                row.remove("deployed_sha_run");
                                row.insert("deployed_sha_script".into(), Json::from(value));
                            }
                        },
                        cx,
                    );
                },
                window,
                cx,
            )
        };
        let remove = self.remove_button(
            "repo-env-remove",
            t(cx, space::REPO_ENV_REMOVE_TOOLTIP, &[]),
            move |this, cx| {
                let mut list = list_at(&this.form.model, &["environments"]).to_vec();
                if at < list.len() {
                    list.remove(at);
                    this.set_list("environments", list, cx);
                }
            },
            cx,
        );
        let body = column(Space::S3)
            .gap_by(Space::S2)
            .child(
                row(Space::S2)
                    .child(div().wide(Width::W40).child(name))
                    .child(spacer())
                    .child(remove),
            )
            .child(self.mode_tabs("repo-env-script", target, run, cx))
            .child(script);
        div()
            .id(("repo-env-row", at))
            .child(mark("repo-env", body))
            .into_any_element()
    }

    fn environments(&mut self, window: &mut Window, cx: &mut Context<Self>) -> gpui::Div {
        let count = list_at(&self.form.model, &["environments"]).len();
        let rows: Vec<AnyElement> = (0..count).map(|at| self.env_row(at, window, cx)).collect();
        let add = self.dialog_button(
            "repo-add-env",
            t(cx, space::REPO_ENV_ADD_LABEL, &[]),
            |this, cx| {
                let mut list = list_at(&this.form.model, &["environments"]).to_vec();
                list.push(serde_json::json!({ "name": "" }));
                this.set_list("environments", list, cx);
            },
            cx,
        );
        let mut out = column(Space::S3)
            .child(field_legend(t(
                cx,
                space::REPO_CONFIG_ENVIRONMENTS_TITLE,
                &[],
            )))
            .child(muted(t(
                cx,
                space::REPO_CONFIG_ENVIRONMENTS_INTRO_HINT,
                &[("command", VERSION_EXAMPLE.into())],
            )));
        out = if rows.is_empty() {
            out.child(mark(
                "repo-env-empty",
                div().child(inline_state(InlineKind::Empty).child(text(t(
                    cx,
                    common::NO_ENVIRONMENTS_EMPTY,
                    &[],
                )))),
            ))
        } else {
            out.children(rows)
        };
        out.children(
            self.error_for("/environments")
                .map(|e| error_line("repo-env-error", e)),
        )
        .child(h_flex().items_stretch().child(add))
    }

    fn service_row(
        &mut self,
        at: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let reference = list_at(&self.form.model, &["services"]).get(at).cloned();
        let picker = self.script_ref(
            "repo-service",
            Target::Service(at),
            Place::Service,
            reference.as_ref(),
            window,
            cx,
        );
        let remove = self.remove_button(
            "repo-service-remove",
            t(cx, space::REPO_CONFIG_SERVICES_REMOVE_TOOLTIP, &[]),
            move |this, cx| {
                let mut list = list_at(&this.form.model, &["services"]).to_vec();
                if at < list.len() {
                    list.remove(at);
                    this.set_list("services", list, cx);
                } else {
                    this.blank_service = false;
                    cx.notify();
                }
            },
            cx,
        );
        let body = row(Space::S2)
            .items_start()
            .child(spacer().min_w_0().child(picker))
            .child(remove);
        div()
            .id(("repo-service-row", at))
            .child(mark("repo-service", body))
            .into_any_element()
    }

    fn services(&mut self, window: &mut Window, cx: &mut Context<Self>) -> gpui::Div {
        let count =
            list_at(&self.form.model, &["services"]).len() + usize::from(self.blank_service);
        let rows: Vec<AnyElement> = (0..count)
            .map(|at| self.service_row(at, window, cx))
            .collect();
        let add = self
            .dialog_button(
                "repo-add-service",
                t(cx, space::REPO_CONFIG_SERVICES_ADD_LABEL, &[]),
                |this, cx| {
                    this.blank_service = true;
                    cx.notify();
                },
                cx,
            )
            .disabled(self.disabled() || self.blank_service);
        let mut out = column(Space::S3)
            .child(field_legend(t(cx, common::REQUIRED_SERVICES_TITLE, &[])))
            .child(muted(t(cx, space::REPO_CONFIG_SERVICES_INTRO_HINT, &[])));
        out = if rows.is_empty() {
            out.child(mark(
                "repo-services-empty",
                div().child(inline_state(InlineKind::Empty).child(text(t(
                    cx,
                    space::REPO_CONFIG_SERVICES_EMPTY,
                    &[],
                )))),
            ))
        } else {
            out.children(rows)
        };
        out.children(
            self.error_for("/services")
                .map(|e| error_line("repo-services-error", e)),
        )
        .child(h_flex().items_stretch().child(add))
    }

    pub(super) fn fields(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.choices = Rc::new(Choices::read(cx));
        let out = column(Space::S3)
            .gap_by(Space::S4)
            .text_color(colours::FG.hsla())
            .child(self.repository(window, cx))
            .child(self.worktrees(window, cx))
            .child(self.branches(window, cx))
            .child(self.environments(window, cx))
            .child(self.services(window, cx));
        mark("repo-config-form", out).into_any_element()
    }
}

fn mode_key(target: Target) -> String {
    match target {
        Target::Prepare => "prepare".into(),
        Target::Env(at) => format!("env-{at}"),
        Target::Service(at) => format!("service-{at}"),
    }
}
