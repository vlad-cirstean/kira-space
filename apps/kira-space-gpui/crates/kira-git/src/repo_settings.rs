//! The repository settings dialog: only the leaves the user changed are saved.

use kira_ui::column;
use kira_ui::controls::Tone;
use kira_ui::controls::hint;
use kira_ui::controls::toned;
use kira_ui::scale::SETTING_FIELD_W;
use kira_ui::scale::Space;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, EventEmitter, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Subscription, Window, div, px,
};
use gpui_component::IndexPath;
use gpui_component::input::{InputEvent, InputState, TextareaState};
use gpui_component::select::{SelectEvent, SelectState};
use kira_core::dialogs::confirm::Tone as Ahead;
use kira_core::text::{t, toggle_items};
use kira_core::view::dialog_host::{DialogView, framed, primary_button};
use kira_git_state::repo_settings::RepoSettings;
use kira_i18n::Arg;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, git};
use kira_ui::forms::field_legend;
use kira_ui::forms::{
    Choice, SelectSize, ToggleSize, ToggleVariant, field, form_checkbox, form_select,
    form_textarea, number_stepper, toggle_group,
};
use kira_ui::mark::mark;
use kira_ui::overlay::dialog::DialogSize;

use kira_wire::gitrpc::{RepoSettingsPatchWire, RepoSettingsSnapshot};

const PAGE_SIZE: std::ops::RangeInclusive<i64> = 100..=50_000;

pub(crate) struct Closed;

pub(crate) struct RepoSettingsDialog {
    top: bool,
    settings: Entity<RepoSettings>,
    /// What the draft was copied from, so an unedited leaf never overwrites a newer value.
    base: RepoSettingsSnapshot,
    draft: RepoSettingsSnapshot,
    page_size: Entity<InputState>,
    candidates: Entity<TextareaState>,
    hosts: Entity<SelectState<Vec<Choice>>>,
    /// The value behind each row of the host select.
    host_ids: Vec<String>,
    host_names: Vec<SharedString>,
    /// The typed page size is a whole number in range.
    valid: bool,
    saving: bool,
    error: Option<String>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<Closed> for RepoSettingsDialog {}

/// The leaves of `draft` that differ from `base`.
fn changed(
    base: &RepoSettingsSnapshot,
    draft: &RepoSettingsSnapshot,
) -> Option<RepoSettingsPatchWire> {
    macro_rules! leaf {
        ($name:ident) => {
            (base.$name != draft.$name).then(|| draft.$name.clone())
        };
    }
    let patch = RepoSettingsPatchWire {
        kira_space_graph_page_size: leaf!(kira_space_graph_page_size),
        kira_space_graph_scope: leaf!(kira_space_graph_scope),
        kira_space_stash_show_in_graph: leaf!(kira_space_stash_show_in_graph),
        kira_space_stash_include_untracked: leaf!(kira_space_stash_include_untracked),
        kira_space_review_base_candidates: leaf!(kira_space_review_base_candidates),
        kira_space_pull_strategy: leaf!(kira_space_pull_strategy),
        kira_space_git_host_provider: leaf!(kira_space_git_host_provider),
        kira_space_checkout_auto_stash: leaf!(kira_space_checkout_auto_stash),
        ..RepoSettingsPatchWire::default()
    };
    (patch != RepoSettingsPatchWire::default()).then_some(patch)
}

fn lines(value: &str) -> Vec<String> {
    value
        .split('\n')
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect()
}

impl RepoSettingsDialog {
    pub(crate) fn new(
        settings: Entity<RepoSettings>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let base = settings.read(cx).get().clone();
        let size = base.kira_space_graph_page_size.to_string();
        let candidates = base.kira_space_review_base_candidates.join("\n");
        let page_size = cx.new(|cx| InputState::new(window, cx).default_value(size));
        let candidates = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(1, 10)
                .default_value(candidates)
        });
        let hosts = cx.new(|cx| SelectState::new(Vec::new(), None, window, cx));
        let subscriptions = vec![
            cx.subscribe(&page_size, |this: &mut Self, input, event, cx| {
                if matches!(event, InputEvent::Change) {
                    let typed = input.read(cx).value().trim().parse::<i64>().ok();
                    let size = typed.filter(|size| PAGE_SIZE.contains(size));
                    this.valid = size.is_some();
                    if let Some(size) = size {
                        this.draft.kira_space_graph_page_size = size;
                    }
                    cx.notify();
                }
            }),
            cx.subscribe(&candidates, |this: &mut Self, input, event, cx| {
                if matches!(event, InputEvent::Change) {
                    this.draft.kira_space_review_base_candidates = lines(&input.read(cx).value());
                    cx.notify();
                }
            }),
            cx.subscribe(
                &hosts,
                |this: &mut Self, hosts, _: &SelectEvent<Vec<Choice>>, cx| {
                    let row = hosts.read(cx).selected_index(cx).map(|at| at.row);
                    if let Some(id) = row.and_then(|row| this.host_ids.get(row)) {
                        this.draft.kira_space_git_host_provider = id.clone();
                        cx.notify();
                    }
                },
            ),
            cx.observe_in(&settings, window, |this: &mut Self, _, window, cx| {
                this.offer_hosts(window, cx);
            }),
        ];
        settings.update(cx, |settings, cx| settings.load_providers(cx));
        let mut this = Self {
            top: true,
            settings,
            draft: base.clone(),
            base,
            page_size,
            candidates,
            hosts,
            host_ids: Vec::new(),
            host_names: Vec::new(),
            valid: true,
            saving: false,
            error: None,
            _subscriptions: subscriptions,
        };
        this.offer_hosts(window, cx);
        this
    }

    fn offer_hosts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut ids = vec!["auto".to_owned(), "off".to_owned()];
        let mut choices = vec![
            Choice(t(cx, git::DIALOG_REPO_SETTINGS_HOST_AUTO_OPTION, &[]).into()),
            Choice(t(cx, common::OFF_STATUS, &[]).into()),
        ];
        for host in self.settings.read(cx).providers() {
            ids.push(host.id.clone());
            choices.push(Choice(host.label.clone().into()));
        }
        if ids == self.host_ids {
            return;
        }
        let selected = ids
            .iter()
            .position(|id| *id == self.draft.kira_space_git_host_provider)
            .map(IndexPath::new);
        self.host_ids = ids;
        self.host_names = choices.iter().map(|choice| choice.0.clone()).collect();
        self.hosts.update(cx, |hosts, cx| {
            hosts.set_items(choices, window, cx);
            hosts.set_selected_index(selected, window, cx);
        });
        cx.notify();
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        if !self.valid || self.saving {
            return;
        }
        let Some(patch) = changed(&self.base, &self.draft) else {
            cx.emit(Closed);
            return;
        };
        self.saving = true;
        let call = self
            .settings
            .update(cx, |settings, cx| settings.set(patch, cx));
        cx.spawn(async move |this, cx| {
            let outcome = call.await;
            this.update(cx, |this, cx| {
                this.saving = false;
                match outcome {
                    Ok(()) => cx.emit(Closed),
                    Err(error) => this.error = Some(error.to_string()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn check(
        &self,
        id: &'static str,
        label: Message,
        on: bool,
        cx: &mut Context<Self>,
        set: fn(&mut RepoSettingsSnapshot, bool),
    ) -> AnyElement {
        let this = cx.entity().downgrade();
        form_checkbox(id, t(cx, label, &[]))
            .field_label()
            .checked(on)
            .on_change(move |on, _, cx| {
                this.update(cx, |this, cx| {
                    set(&mut this.draft, on);
                    cx.notify();
                })
                .ok();
            })
            .into_any_element()
    }

    fn choice(
        &self,
        id: &'static str,
        options: &[(&'static str, Message)],
        chosen: &str,
        cx: &mut Context<Self>,
        set: fn(&mut RepoSettingsSnapshot, String),
    ) -> AnyElement {
        let items = toggle_items(options, cx);
        let this = cx.entity().downgrade();
        let group = toggle_group(id, items, vec![SharedString::from(chosen.to_owned())])
            .variant(ToggleVariant::Outline)
            .size(ToggleSize::KiraLg)
            .on_change(move |chosen, _, cx| {
                // Pressing the pressed one keeps it.
                let Some(chosen) = chosen.first().map(ToString::to_string) else {
                    return;
                };
                this.update(cx, |this, cx| {
                    set(&mut this.draft, chosen);
                    cx.notify();
                })
                .ok();
            });
        div().flex().child(group).into_any_element()
    }

    fn body(&self, cx: &mut Context<Self>) -> AnyElement {
        let draft = self.draft.clone();
        let say = |cx: &App, message: Message| t(cx, message, &[]);
        let page_label = say(cx, git::DIALOG_REPO_SETTINGS_PAGE_SIZE_LABEL);
        let mut page = field(page_label.clone()).child(
            div().w(px(SETTING_FIELD_W)).child(
                number_stepper("repo-settings-page-size", &self.page_size)
                    .label(page_label)
                    .invalid(!self.valid),
            ),
        );
        if !self.valid {
            let (min, max) = (PAGE_SIZE.start().to_string(), PAGE_SIZE.end().to_string());
            page = page.error(t(
                cx,
                git::DIALOG_REPO_SETTINGS_PAGE_SIZE_ERROR,
                &[
                    ("min", Arg::from(min.as_str())),
                    ("max", Arg::from(max.as_str())),
                ],
            ));
        }
        let scope = self.choice(
            "repo-settings-scope",
            &[
                ("all", git::DIALOG_REPO_SETTINGS_SCOPE_ALL_OPTION),
                ("head", git::DIALOG_REPO_SETTINGS_SCOPE_HEAD_OPTION),
            ],
            &draft.kira_space_graph_scope,
            cx,
            |draft, value| draft.kira_space_graph_scope = value,
        );
        let auto_stash = self.check(
            "repo-settings-auto-stash",
            git::DIALOG_REPO_SETTINGS_AUTO_STASH_LABEL,
            draft.kira_space_checkout_auto_stash,
            cx,
            |draft, on| draft.kira_space_checkout_auto_stash = on,
        );
        let show_stash = self.check(
            "repo-settings-show-stash",
            git::DIALOG_REPO_SETTINGS_SHOW_IN_GRAPH_LABEL,
            draft.kira_space_stash_show_in_graph,
            cx,
            |draft, on| draft.kira_space_stash_show_in_graph = on,
        );
        let untracked = self.check(
            "repo-settings-untracked",
            git::DIALOG_REPO_SETTINGS_INCLUDE_UNTRACKED_LABEL,
            draft.kira_space_stash_include_untracked,
            cx,
            |draft, on| draft.kira_space_stash_include_untracked = on,
        );
        let strategy = self.choice(
            "repo-settings-pull",
            &[
                ("auto", git::PULL_STRATEGY_AUTO_OPTION),
                ("ff-only", git::PULL_STRATEGY_FF_ONLY_OPTION),
                ("merge", common::MERGE_LABEL),
                ("rebase", common::REBASE_LABEL),
            ],
            &draft.kira_space_pull_strategy,
            cx,
            |draft, value| draft.kira_space_pull_strategy = value,
        );
        let candidates_label = say(cx, git::DIALOG_REPO_SETTINGS_BASE_CANDIDATES_LABEL);
        let host_label = say(cx, git::DIALOG_REPO_SETTINGS_HOST_PROVIDER_LABEL);
        // Web `FieldSet`: no gap under the legend, a wide one between its fields.
        let mut body = column(Space::S5)
            .child(
                column(Space::S0)
                    .child(field_legend(say(cx, common::GRAPH_LABEL)))
                    .child(
                        column(Space::S6)
                            .child(page)
                            .child(field(say(cx, common::FIELD_SCOPE_LABEL)).child(scope)),
                    ),
            )
            .child(
                column(Space::S0)
                    .child(field_legend(say(
                        cx,
                        git::DIALOG_REPO_SETTINGS_CHECKOUT_LABEL,
                    )))
                    .child(
                        column(Space::S6)
                            .child(auto_stash)
                            .child(hint(say(cx, git::DIALOG_REPO_SETTINGS_AUTO_STASH_HINT))),
                    ),
            )
            .child(
                column(Space::S0)
                    .child(field_legend(say(cx, git::TOOLBAR_STASH_LABEL)))
                    .child(column(Space::S6).child(show_stash).child(untracked)),
            )
            .child(
                column(Space::S0)
                    .child(field_legend(say(
                        cx,
                        git::DIALOG_REPO_SETTINGS_REVIEW_LABEL,
                    )))
                    .child(
                        column(Space::S6).child(
                            field(candidates_label.clone()).child(
                                form_textarea("repo-settings-candidates", &self.candidates)
                                    .label(candidates_label)
                                    .font_data(),
                            ),
                        ),
                    ),
            )
            .child(
                column(Space::S0)
                    .child(field_legend(say(cx, common::GIT_HOST_LABEL)))
                    .child(
                        column(Space::S6).child(field(host_label.clone()).child(form_select(
                            "repo-settings-host",
                            &self.hosts,
                            host_label,
                            SelectSize::KiraLg,
                            false,
                            false,
                            &self.host_names,
                        ))),
                    ),
            )
            .child(
                column(Space::S0)
                    .child(field_legend(say(cx, common::ACTION_PULL_LABEL)))
                    .child(column(Space::S6).child(
                        field(say(cx, git::DIALOG_REPO_SETTINGS_STRATEGY_LABEL)).child(strategy),
                    )),
            );
        if let Some(error) = &self.error {
            let message = t(
                cx,
                git::DIALOG_REPO_SETTINGS_SAVE_ERROR_ERROR,
                &[("error", Arg::from(error.as_str()))],
            );
            body = body.child(mark("repo-settings-error", toned(Tone::Error, message)));
        }
        body.into_any_element()
    }
}

impl DialogView for RepoSettingsDialog {
    fn set_top(&mut self, top: bool) {
        self.top = top;
    }
}

impl Render for RepoSettingsDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity().downgrade();
        let save = cx.entity().downgrade();
        framed(
            "repo-settings-dialog",
            t(cx, git::TOOLBAR_REPO_SETTINGS_TOOLTIP, &[]),
            cx,
        )
        .top(self.top)
        .size(DialogSize::Md)
        .dirty(changed(&self.base, &self.draft).is_some())
        .on_close(move |_, cx| {
            this.update(cx, |_, cx| cx.emit(Closed)).ok();
        })
        .body(self.body(cx))
        .footer(
            primary_button(
                "repo-settings-save",
                t(cx, common::ACTION_SAVE_LABEL, &[]),
                Ahead::Primary,
            )
            .disabled(!self.valid || self.saving)
            .on_press(move |_, cx| {
                save.update(cx, |this, cx| this.save(cx)).ok();
            }),
        )
    }
}
