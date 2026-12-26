//! Import from and Export to a provider's own user-level config, and the backups an export took.
//! Secret values never reach this page: a slot shows its name and the mask.

use kira_ui::column;
use kira_ui::controls::{error_alert, muted, subtle};
use kira_ui::row;
use kira_ui::scale::{Extent, Space, Width};
use kira_ui::style::KiraStyle as _;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use gpui::{
    AnyElement, App, AppContext as _, ClipboardItem, Context, Div, Entity, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, WeakEntity, Window, div,
};
use gpui_component::select::{SelectEvent, SelectState};
use kira_core::behaviour::action::AsyncAction;
use kira_core::clock::Clock;
use kira_core::dialogs::confirm::Question;
use kira_core::dialogs::confirm::Tone as SubmitTone;
use kira_core::text::t;
use kira_core::view::confirm::ask_view;
use kira_core::view::dialog_host::{
    DialogHost, DialogView, discard_and_close, framed, primary_button, submits,
};
use kira_editor::{DiffView, EditorLanguage};
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, space};
use kira_query::client::{self, Keep};
use kira_query::key::{Key, Prefix};
use kira_query::query::Query;
use kira_ui::controls::{
    AlertVariant, BadgeVariant, ButtonSize, ButtonVariant, action_button, alert, badge, disclosure,
    empty_state,
};
use kira_ui::forms::{Pick, form_checkbox, pick_select};
use kira_ui::log::op_log_code_block;
use kira_ui::overlay::{Dialog, DialogSize};
use kira_ui::scroll::ThumbsOf as _;
use kira_ui::{mark, text};
use kira_wire::agentport::{self, Backup, ExportPreview, ImportPreview, PortProvider, PortResult};
use kira_wire::bridge;

const MASK: &str = "••••••••";

pub(crate) type PortHost = DialogHost<PortDialog>;

type ModeSelect = (Entity<SelectState<Vec<Pick>>>, Subscription);

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum PortKind {
    Import,
    Export,
    Backups,
}

enum Preview {
    Import(ImportPreview),
    Export(ExportPreview),
}

impl Preview {
    fn token(&self) -> &str {
        match self {
            Self::Import(p) => &p.token,
            Self::Export(p) => &p.token,
        }
    }
}

/// Drops the server's copy of a preview nobody applies.
fn cancel(token: String, cx: &mut App) {
    let call = client::call(
        bridge::AGENT_PORT_SERVICE_CANCEL,
        (agentport::CancelArgs { token },),
        cx,
    );
    cx.spawn(async move |_| {
        if let Err(error) = call.wait().await {
            kira_core::log::warn("ade", "cancel agent port preview", Some(&error));
        }
    })
    .detach();
}

pub(crate) struct PortDialog {
    kind: PortKind,
    provider: PortProvider,
    host: WeakEntity<PortHost>,
    top: bool,
    preview: Option<Preview>,
    result: Option<PortResult>,
    loading: AsyncAction,
    apply: AsyncAction,
    /// Import: the picked item ids, and the mode of each item that has modes.
    picked: BTreeSet<String>,
    modes: BTreeMap<String, String>,
    selects: HashMap<String, ModeSelect>,
    /// Export: the file roles to write, and whether to register the MCP servers.
    roles: BTreeSet<String>,
    servers: bool,
    open: BTreeSet<String>,
    diffs: HashMap<String, Entity<DiffView>>,
    items_scroll: ScrollHandle,
    backups: Option<(Query<Vec<Backup>>, Subscription)>,
    _release: Subscription,
}

impl PortDialog {
    pub(crate) fn new(
        kind: PortKind,
        provider: PortProvider,
        host: WeakEntity<PortHost>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let release = cx.on_release(|this: &mut Self, cx| {
            if this.result.is_none()
                && let Some(preview) = &this.preview
            {
                cancel(preview.token().to_owned(), cx);
            }
        });
        let mut this = Self {
            kind,
            provider,
            host,
            top: true,
            preview: None,
            result: None,
            loading: AsyncAction::default(),
            apply: AsyncAction::default(),
            picked: BTreeSet::new(),
            modes: BTreeMap::new(),
            selects: HashMap::new(),
            roles: BTreeSet::new(),
            servers: true,
            open: BTreeSet::new(),
            diffs: HashMap::new(),
            items_scroll: ScrollHandle::new(),
            backups: None,
            _release: release,
        };
        match kind {
            PortKind::Backups => {
                let args = (agentport::BackupsArgs {
                    provider: this.provider.id.clone(),
                },);
                match Key::new(bridge::AGENT_PORT_SERVICE_BACKUPS, &args) {
                    Ok(key) => {
                        let query = Query::new(&key, Keep::Idle, cx);
                        let subscription = query.observe(cx);
                        this.backups = Some((query, subscription));
                    }
                    Err(error) => kira_core::log::warn("ade", "agent backups read", Some(&error)),
                }
            }
            PortKind::Import | PortKind::Export => this.load(window, cx),
        }
        this
    }

    fn load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.result = None;
        self.loading.reset();
        let provider = self.provider.id.clone();
        let import = (self.kind == PortKind::Import).then(|| {
            client::call(
                bridge::AGENT_PORT_SERVICE_IMPORT_PREVIEW,
                (agentport::ImportPreviewArgs {
                    provider: provider.clone(),
                },),
                cx,
            )
        });
        let export = (self.kind == PortKind::Export).then(|| {
            client::call(
                bridge::AGENT_PORT_SERVICE_EXPORT_PREVIEW,
                (agentport::ExportPreviewArgs { provider },),
                cx,
            )
        });
        // Not through `loading.run`: an answer for a closed dialog still has its preview to drop.
        let handle = window.window_handle();
        cx.spawn(async move |this, cx| {
            let answer = match (import, export) {
                (Some(call), _) => call.wait().await.map(Preview::Import),
                (_, Some(call)) => call.wait().await.map(Preview::Export),
                (None, None) => return,
            };
            let token = answer.as_ref().ok().map(|p| p.token().to_owned());
            let kept = handle.update(cx, |_, window, cx| {
                this.update(cx, |this, cx| {
                    match answer {
                        Ok(preview) => this.loaded(preview, window, cx),
                        Err(error) => {
                            this.preview = None;
                            this.loading.fail(error);
                        }
                    }
                    cx.notify();
                })
                .is_ok()
            });
            if !matches!(kept, Ok(true))
                && let Some(token) = token
            {
                cx.update(|cx| cancel(token, cx));
            }
        })
        .detach();
        cx.notify();
    }

    /// Seeds the selection from a fresh preview.
    fn loaded(&mut self, preview: Preview, window: &mut Window, cx: &mut Context<Self>) {
        self.selects.clear();
        self.diffs.clear();
        self.open.clear();
        match &preview {
            Preview::Import(p) => {
                self.picked = defaults(p);
                self.modes = p
                    .items
                    .iter()
                    .filter_map(|i| Some((i.id.clone(), i.modes.first()?.clone())))
                    .collect();
                for item in p.items.iter().filter(|i| !i.modes.is_empty()) {
                    let select = self.mode_select(&item.id, &item.modes, window, cx);
                    self.selects.insert(item.id.clone(), select);
                }
            }
            Preview::Export(p) => {
                self.roles = p
                    .files
                    .iter()
                    .filter(|f| f.changed)
                    .map(|f| f.role.clone())
                    .collect();
                self.servers = true;
            }
        }
        self.preview = Some(preview);
    }

    fn mode_select(
        &self,
        id: &str,
        modes: &[String],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ModeSelect {
        let choices = mode_picks(modes, cx);
        let first = Some(gpui_component::IndexPath::default());
        let state = cx.new(|cx| SelectState::new(choices, first, window, cx));
        let id = id.to_owned();
        let subscription = cx.subscribe(
            &state,
            move |this: &mut Self, _, event: &SelectEvent<Vec<Pick>>, cx| {
                let SelectEvent::Confirm(mode) = event;
                if let Some(mode) = mode {
                    this.modes.insert(id.clone(), mode.to_string());
                    cx.notify();
                }
            },
        );
        (state, subscription)
    }

    fn busy(&self) -> bool {
        let previewing = self.kind != PortKind::Backups
            && self.preview.is_none()
            && self.result.is_none()
            && self.loading.error().is_none();
        previewing || self.apply.pending()
    }

    fn error(&self) -> Option<String> {
        self.apply
            .error()
            .or_else(|| self.loading.error())
            .map(str::to_owned)
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        let done = |result, this: &mut Self, _: &mut Context<Self>| {
            this.result = Some(result);
            this.preview = None;
        };
        match &self.preview {
            Some(Preview::Import(p)) => {
                let args = agentport::ImportApplyArgs {
                    token: p.token.clone(),
                    items: p
                        .items
                        .iter()
                        .filter(|i| self.picked.contains(&i.id))
                        .map(|i| agentport::ImportSelection {
                            id: i.id.clone(),
                            mode: self.modes.get(&i.id).cloned().unwrap_or_default(),
                        })
                        .collect(),
                };
                if args.items.is_empty() {
                    return;
                }
                self.apply.run(
                    cx,
                    |this| &mut this.apply,
                    move |cx| {
                        client::call(bridge::AGENT_PORT_SERVICE_IMPORT_APPLY, (args,), cx).wait()
                    },
                    move |result, this, cx| {
                        // An import changes the shared settings and context.
                        client::invalidate(&Prefix::method(bridge::AGENT_SETTINGS_SERVICE_GET), cx);
                        client::invalidate(&Prefix::method(bridge::AGENT_CONTEXT_SERVICE_GET), cx);
                        done(result, this, cx);
                    },
                );
            }
            Some(Preview::Export(p)) => {
                let args = agentport::ExportApplyArgs {
                    token: p.token.clone(),
                    files: p
                        .files
                        .iter()
                        .filter(|f| self.roles.contains(&f.role))
                        .map(|f| f.role.clone())
                        .collect(),
                    servers: self.servers,
                };
                self.apply.run(
                    cx,
                    |this| &mut this.apply,
                    move |cx| {
                        client::call(bridge::AGENT_PORT_SERVICE_EXPORT_APPLY, (args,), cx).wait()
                    },
                    move |result, this, cx| {
                        // An export takes backups.
                        client::invalidate(&Prefix::method(bridge::AGENT_PORT_SERVICE_BACKUPS), cx);
                        done(result, this, cx);
                    },
                );
            }
            None => {}
        }
    }

    fn ask_restore(&mut self, backup: &Backup, window: &mut Window, cx: &mut Context<Self>) {
        self.apply.reset();
        let question = Question::danger(
            t(cx, space::ADE_PORT_BACKUP_LIST_CONFIRM_TITLE, &[]),
            t(
                cx,
                space::ADE_PORT_BACKUP_LIST_CONFIRM_BODY,
                &[
                    ("file", Arg::Text(backup.file.clone())),
                    ("target", Arg::Text(backup.target.clone())),
                ],
            ),
            t(cx, common::ACTION_RESTORE_LABEL, &[]),
        );
        let file = backup.file.clone();
        ask_view(question, window, cx, move |this, _, cx| {
            this.restore(file, cx)
        });
    }

    fn restore(&mut self, file: String, cx: &mut Context<Self>) {
        let args = agentport::RestoreArgs {
            provider: self.provider.id.clone(),
            file,
        };
        self.apply.run(
            cx,
            |this| &mut this.apply,
            move |cx| client::call(bridge::AGENT_PORT_SERVICE_RESTORE, (args,), cx).wait(),
            |result, this, cx| {
                // A restore backs up the file it replaces.
                client::invalidate(&Prefix::method(bridge::AGENT_PORT_SERVICE_BACKUPS), cx);
                this.result = Some(result);
            },
        );
    }

    fn frame(&self, id: &'static str, title: String, size: DialogSize, cx: &App) -> Dialog {
        let host = self.host.clone();
        framed(id, title, cx)
            .close_testid("ade-port-close")
            .size(size)
            .top(self.top)
            .on_close(move |window, cx| {
                let host = host.clone();
                window.defer(cx, move |window, cx| {
                    host.update(cx, |host, cx| host.close(window, cx)).ok();
                });
            })
    }

    fn titled(&self, key: kira_i18n::message::Message, cx: &App) -> String {
        t(
            cx,
            key,
            &[("agent", Arg::Text(self.provider.label.clone()))],
        )
    }

    /// Mod+Enter applies, as the footer's button does.
    fn chorded(&self, shell: Dialog, something: bool, cx: &mut Context<Self>) -> AnyElement {
        let ready = something && !self.busy();
        submits(
            shell,
            move |this, _, cx| {
                if ready {
                    this.submit(cx);
                }
            },
            cx,
        )
        .into_any_element()
    }

    /// The hint and the failure with its retry, above the body of the two preview dialogs.
    fn head(&self, hint: String, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut head = vec![subtle(hint).into_any_element()];
        if let Some(error) = self.error() {
            let line = error_alert("ade-port-error", Some(error));
            head.extend(line.into_iter().map(IntoElement::into_any_element));
            let this = cx.entity();
            let retry = action_button("ade-port-retry")
                .label(t(cx, space::ADE_PORT_RETRY_LABEL, &[]))
                .variant(ButtonVariant::Dialog)
                .size(ButtonSize::KiraLg)
                .pending(self.busy())
                .on_press(move |window, cx| {
                    this.update(cx, |this, cx| {
                        this.apply.reset();
                        this.load(window, cx);
                    });
                });
            head.push(div().flex().child(retry).into_any_element());
        }
        head
    }

    fn footer(&self, label: String, disabled: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        primary_button("ade-port-apply", label, SubmitTone::Primary)
            .disabled(disabled)
            .pending(self.busy())
            .on_press(move |_, cx| this.update(cx, |this, cx| this.submit(cx)))
    }

    fn import_dialog(&self, window: &mut Window, cx: &mut Context<Self>) -> Dialog {
        let title = self.titled(space::ADE_PORT_IMPORT_DIALOG_TITLE, cx);
        let mut shell = self
            .frame("ade-port-import-dialog", title, DialogSize::Xxl, cx)
            .fixed_height(true);
        if let Some(result) = &self.result {
            return shell.body(outcome(result, false, cx));
        }
        let preview = match &self.preview {
            Some(Preview::Import(p)) => Some(p),
            _ => None,
        };
        let dirty = preview.is_some_and(|p| self.picked != defaults(p));
        shell = shell
            .dirty(dirty)
            .on_discard(discard_and_close(self.host.clone()));
        for part in self.head(t(cx, space::ADE_PORT_IMPORT_DIALOG_HINT, &[]), cx) {
            shell = shell.body(part);
        }
        if let Some(preview) = preview {
            for part in self.import_body(preview, window, cx) {
                shell = shell.body(part);
            }
        }
        let count = i64::try_from(self.picked.len()).unwrap_or(i64::MAX);
        let label = t(
            cx,
            space::ADE_PORT_IMPORT_APPLY_LABEL,
            &[("count", Arg::Count(count))],
        );
        let footer = self.footer(label, self.picked.is_empty(), cx);
        shell.footer(footer)
    }

    fn import_body(
        &self,
        preview: &ImportPreview,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut parts = Vec::new();
        if !preview.sources.is_empty() {
            let rows = preview.sources.iter().map(|source| {
                let mut row =
                    row(Space::S4).child(data_line(source.path.clone()).flex_1().truncate());
                if !source.exists {
                    let label = t(cx, space::ADE_PORT_MISSING_STATUS, &[]);
                    row =
                        row.child(badge(format!("ade-port-missing-{}", source.role)).label(label));
                }
                if !source.problem.is_empty() {
                    row = row.children(kira_ui::forms::error_text([source.problem.clone()]));
                }
                row
            });
            let list = column(Space::S1).min_w_0().children(rows);
            parts.push(mark("ade-port-sources", list).into_any_element());
        }
        parts.extend(notes(&preview.notes));
        if preview.items.is_empty() {
            let hint = subtle(t(cx, space::ADE_PORT_ITEMS_EMPTY_HINT, &[]));
            parts.push(mark("ade-port-none", hint).into_any_element());
            return parts;
        }
        let rows: Vec<AnyElement> = preview
            .items
            .iter()
            .map(|item| self.item_row(item, window, cx))
            .collect();
        // The list takes the height the dialog leaves and scrolls by itself, as the web's.
        let list = kira_ui::column(Space::S0)
            .min_w_0()
            .id("ade-port-items-scroll")
            .flex_1()
            .min_h(Extent::H40.px())
            .overflow_y_scroll()
            .track_scroll(&self.items_scroll)
            .children(rows)
            .thumbs_of(&self.items_scroll);
        parts.push(
            mark("ade-port-items", list)
                .scroll(&self.items_scroll)
                .into_any_element(),
        );
        parts
    }

    fn item_row(
        &self,
        item: &agentport::Item,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = item.id.clone();
        let selectable = item.state == "new" || item.state == "conflict";
        let picked = self.picked.contains(&id);
        let this = cx.entity();
        let pick = id.clone();
        let check = form_checkbox(format!("ade-port-check-{id}"), id.clone())
            .bare()
            .checked(picked)
            .disabled(!selectable)
            .on_change(move |on, _, cx| {
                this.update(cx, |this, cx| {
                    if on {
                        this.picked.insert(pick.clone());
                    } else {
                        this.picked.remove(&pick);
                    }
                    cx.notify();
                });
            });
        let mut head = row(Space::S4)
            .child(check)
            .child(data_line(id.clone()).flex_1().truncate());
        if picked && let Some((state, _)) = self.selects.get(&id) {
            let picks = mode_picks(&item.modes, cx);
            head = head.child(div().wide(Width::W35).child(pick_select(
                format!("ade-port-mode-{id}"),
                state,
                t(cx, space::ADE_PORT_MODE_ARIA, &[]),
                &picks,
                cx,
            )));
        }
        let (variant, status) = match item.state.as_str() {
            "new" => (BadgeVariant::Ok, space::ADE_PORT_STATE_NEW_STATUS),
            "conflict" => (BadgeVariant::Warn, space::ADE_PORT_STATE_CONFLICT_STATUS),
            "same" => (BadgeVariant::Default, space::ADE_PORT_STATE_SAME_STATUS),
            _ => (BadgeVariant::Default, common::SKIPPED_STATUS),
        };
        head = head.child(
            badge(format!("ade-port-state-{id}"))
                .variant(variant)
                .label(t(cx, status, &[])),
        );
        let mut row = column(Space::S2).min_w_0().pad(Space::S4).child(head);
        if !item.reason.is_empty() {
            row = row.child(subtle(item.reason.clone()));
        }
        let language = if id == "context" {
            EditorLanguage::Markdown
        } else {
            EditorLanguage::Yaml
        };
        if !item.text.is_empty() && item.state != "skipped" {
            let colours = language.highlights(&item.text, cx);
            row = row.child(
                op_log_code_block(format!("ade-port-text-{id}"), item.text.clone())
                    .highlights(colours),
            );
        }
        for secret in &item.secrets {
            let label = t(
                cx,
                space::ADE_PORT_SECRET_LABEL,
                &[("name", Arg::Text(secret.name.clone()))],
            );
            let line = data_line(label)
                .flex()
                .gap_by(Space::S2)
                .child(subtle(MASK));
            row = row.child(mark("ade-port-secret", line));
        }
        if !item.current.is_empty() {
            let key = format!("current:{id}");
            let colours = language.highlights(&item.current, cx);
            let block = op_log_code_block(format!("ade-port-current-{id}"), item.current.clone())
                .highlights(colours);
            row = row.child(
                self.toggle(
                    format!("ade-port-current-toggle-{id}"),
                    key,
                    t(cx, space::ADE_PORT_CURRENT_LABEL, &[]),
                    cx,
                )
                .child(block),
            );
        }
        mark(format!("ade-port-item-{id}"), row)
            .data("item-state", item.state.clone())
            .into_any_element()
    }

    /// A disclosure whose open state the dialog keeps under `key`.
    fn toggle(
        &self,
        testid: String,
        key: String,
        label: String,
        cx: &mut Context<Self>,
    ) -> kira_ui::controls::Disclosure {
        let this = cx.entity();
        let open = self.open.contains(&key);
        disclosure(testid)
            .label(label)
            .open(open)
            .on_toggle(move |open, _, cx| {
                let key = key.clone();
                this.update(cx, |this, cx| {
                    if open {
                        this.open.insert(key);
                    } else {
                        this.open.remove(&key);
                    }
                    cx.notify();
                });
            })
    }

    fn export_dialog(&mut self, cx: &mut Context<Self>) -> Dialog {
        let title = self.titled(space::ADE_PORT_EXPORT_DIALOG_TITLE, cx);
        let mut shell = self
            .frame("ade-port-export-dialog", title, DialogSize::Xxl, cx)
            .fixed_height(true);
        if let Some(result) = &self.result {
            return shell.body(outcome(result, true, cx));
        }
        for part in self.head(t(cx, space::ADE_PORT_EXPORT_DIALOG_HINT, &[]), cx) {
            shell = shell.body(part);
        }
        let mut nothing = true;
        if let Some(Preview::Export(preview)) = &self.preview {
            nothing = self.roles.is_empty() && !(self.servers && !preview.servers.is_empty());
            let preview = preview.clone();
            for part in self.export_body(&preview, cx) {
                shell = shell.body(part);
            }
        }
        let label = t(cx, space::ADE_PORT_EXPORT_APPLY_LABEL, &[]);
        let footer = self.footer(label, nothing, cx);
        shell.footer(footer)
    }

    fn export_body(&mut self, preview: &ExportPreview, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut parts = Vec::new();
        if preview.cli_missing {
            let body = text(t(cx, space::ADE_PORT_CLI_MISSING_HINT, &[]));
            let note = div().child(alert(AlertVariant::Warn).child(body));
            parts.push(mark("ade-port-cli-missing", note).into_any_element());
        }
        let mut files =
            column(Space::S2)
                .min_w_0()
                .child(muted(t(cx, common::MODULE_FILES_LABEL, &[])));
        for file in &preview.files {
            files = files.child(self.file_row(file, cx));
        }
        parts.push(mark("ade-port-files", files).into_any_element());
        if !preview.servers.is_empty() {
            parts.push(self.server_list(preview, cx));
        }
        if !preview.env_names.is_empty() {
            let lines: Vec<String> = preview
                .env_names
                .iter()
                .map(|n| format!("export {n}="))
                .collect();
            let lines = lines.join("\n");
            let copied = lines.clone();
            let copy = action_button("ade-port-env-copy")
                .label(t(cx, space::ADE_PORT_ENV_COPY_LABEL, &[]))
                .variant(ButtonVariant::Dialog)
                .size(ButtonSize::KiraLg)
                .on_press(move |_, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
                });
            let section = column(Space::S2)
                .min_w_0()
                .child(muted(t(cx, space::ADE_PORT_ENV_TITLE, &[])))
                .child(subtle(t(cx, space::ADE_PORT_ENV_HINT, &[])))
                .child(op_log_code_block("ade-port-env-lines", lines))
                .child(div().flex().child(copy));
            parts.push(mark("ade-port-env", section).into_any_element());
        }
        if !preview.skipped.is_empty() {
            let rows = preview.skipped.iter().map(|s| {
                kira_ui::row(Space::S2)
                    .items_start()
                    .child(data_line(s.what.clone()))
                    .child(div().child(text(s.reason.clone())))
            });
            let section = column(Space::S2)
                .min_w_0()
                .child(muted(t(cx, space::ADE_PORT_SKIPPED_TITLE, &[])))
                .children(rows);
            parts.push(mark("ade-port-skipped", section).into_any_element());
        }
        parts.extend(notes(&preview.notes));
        parts
    }

    fn file_row(&mut self, file: &agentport::ExportFile, cx: &mut Context<Self>) -> AnyElement {
        let role = file.role.clone();
        let this = cx.entity();
        let pick = role.clone();
        let name = file_name(&file.path).to_owned();
        let check = form_checkbox(format!("ade-port-file-check-{role}"), name.clone())
            .bare()
            .checked(self.roles.contains(&role))
            .disabled(!file.changed)
            .on_change(move |on, _, cx| {
                this.update(cx, |this, cx| {
                    if on {
                        this.roles.insert(pick.clone());
                    } else {
                        this.roles.remove(&pick);
                    }
                    cx.notify();
                });
            });
        let (variant, status) = if !file.changed {
            (BadgeVariant::Default, space::ADE_PORT_FILE_UNCHANGED_STATUS)
        } else if file.exists {
            (BadgeVariant::Warn, common::CHANGED_STATUS)
        } else {
            (BadgeVariant::Warn, space::ADE_PORT_FILE_NEW_STATUS)
        };
        let head = row(Space::S4)
            .child(check)
            .child(data_line(file.path.clone()).flex_1().truncate())
            .child(
                badge(format!("ade-port-file-state-{role}"))
                    .variant(variant)
                    .label(t(cx, status, &[])),
            );
        let mut row = column(Space::S2).min_w_0().child(head);
        if file.changed {
            let key = format!("diff:{role}");
            let mut toggle = self.toggle(
                format!("ade-port-file-toggle-{role}"),
                key.clone(),
                name,
                cx,
            );
            if self.open.contains(&key) {
                let language = match file.language.as_str() {
                    "json" => EditorLanguage::Json,
                    _ => EditorLanguage::Text,
                };
                let diff = self.diffs.entry(role.clone()).or_insert_with(|| {
                    let (before, after) = (file.before.clone(), file.after.clone());
                    cx.new(|cx| {
                        DiffView::new(before, after, language, cx)
                            .with_fixed_font()
                            .wrapped()
                    })
                });
                toggle = toggle.child(div().h(Extent::H60.px()).child(diff.clone()));
            }
            row = row.child(toggle);
        }
        mark(format!("ade-port-file-{role}"), row).into_any_element()
    }

    fn server_list(&self, preview: &ExportPreview, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity();
        let check = form_checkbox(
            "ade-port-servers-check",
            t(cx, space::ADE_PORT_SERVERS_TITLE, &[]),
        )
        .checked(self.servers)
        .disabled(preview.cli_missing)
        .on_change(move |on, _, cx| {
            this.update(cx, |this, cx| {
                this.servers = on;
                cx.notify();
            });
        });
        let mut section = column(Space::S2).min_w_0().child(check);
        for server in &preview.servers {
            let (variant, action) = if server.action == "replace" {
                (BadgeVariant::Warn, space::ADE_PORT_REPLACE_STATUS)
            } else {
                (BadgeVariant::Ok, common::ACTION_ADD_LABEL)
            };
            let target = format!("{} {}", server.transport, server.target);
            let row = row(Space::S4)
                .child(data_line(server.name.clone()))
                .child(subtle(target).flex_1().min_w_0().truncate())
                .child(
                    badge(format!("ade-port-server-action-{}", server.name))
                        .variant(variant)
                        .label(t(cx, action, &[])),
                );
            section = section.child(mark(format!("ade-port-server-{}", server.name), row));
        }
        mark("ade-port-server-list", section).into_any_element()
    }

    fn backups_dialog(&mut self, cx: &mut Context<Self>) -> Dialog {
        let title = self.titled(space::ADE_PORT_BACKUP_LIST_TITLE, cx);
        let mut shell = self
            .frame("ade-port-backups-dialog", title, DialogSize::Lg, cx)
            .body(subtle(t(cx, space::ADE_PORT_BACKUP_LIST_HINT, &[])));
        let state = self.backups.as_ref().map(|(query, _)| query.state(cx));
        let read_error = state
            .as_ref()
            .and_then(|s| s.error)
            .map(kira_query::error::error_text);
        let loading = state
            .as_ref()
            .is_some_and(|s| s.data.is_none() && s.loading);
        let rows: Vec<Backup> = state.and_then(|s| s.data.cloned()).unwrap_or_default();
        if let Some(error) = self.apply.error().map(str::to_owned).or(read_error) {
            for line in error_alert("ade-port-error", Some(error)) {
                shell = shell.body(line);
            }
        }
        if let Some(result) = &self.result {
            shell = shell.body(outcome(result, true, cx));
        }
        if rows.is_empty() {
            if loading {
                return shell;
            }
            let empty = empty_state(t(cx, space::ADE_PORT_BACKUP_LIST_EMPTY_TITLE, &[]))
                .icon("history")
                .testid("ade-port-backups-empty");
            return shell.body(empty);
        }
        let mut list = column(Space::S4).min_w_0();
        for backup in rows {
            list = list.child(self.backup_row(backup, cx));
        }
        shell.body(mark("ade-port-backup-list", list))
    }

    fn backup_row(&self, backup: Backup, cx: &mut Context<Self>) -> AnyElement {
        let file = backup.file.clone();
        let taken = Clock::date_time(&backup.taken, cx).unwrap_or_else(|| backup.taken.clone());
        let size = kira_i18n::format::bytes(backup.size as f64);
        let this = cx.entity();
        let asked = backup.clone();
        let restore = action_button(format!("ade-port-restore-{file}"))
            .label(t(cx, common::ACTION_RESTORE_LABEL, &[]))
            .variant(ButtonVariant::Dialog)
            .size(ButtonSize::KiraLg)
            .disabled(!backup.restorable)
            .pending(self.apply.pending())
            .on_press(move |window, cx| {
                this.update(cx, |this, cx| this.ask_restore(&asked, window, cx));
            });
        let head = row(Space::S4)
            .child(data_line(file.clone()).flex_1().truncate())
            .child(badge(format!("ade-port-target-{file}")).label(backup.target.clone()))
            .child(subtle(taken).flex_none())
            .child(subtle(size).flex_none())
            .child(restore);
        let mut row = column(Space::S2).min_w_0().child(head);
        if !backup.restorable {
            row = row.child(mark(
                format!("ade-port-backup-reason-{file}"),
                subtle(backup.reason.clone()),
            ));
        }
        mark(format!("ade-port-backup-{file}"), row)
            .data("role", backup.role.clone())
            .into_any_element()
    }
}

impl DialogView for PortDialog {
    fn set_top(&mut self, top: bool) {
        self.top = top;
    }
}

impl Render for PortDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        match self.kind {
            PortKind::Import => {
                let shell = self.import_dialog(window, cx);
                self.chorded(shell, !self.picked.is_empty(), cx)
            }
            PortKind::Export => {
                let shell = self.export_dialog(cx);
                let something = !self.roles.is_empty() || self.servers;
                self.chorded(shell, something, cx)
            }
            PortKind::Backups => self.backups_dialog(cx).into_any_element(),
        }
    }
}

/// The ids an import starts with: what Kira does not have yet.
fn defaults(preview: &ImportPreview) -> BTreeSet<String> {
    preview
        .items
        .iter()
        .filter(|i| i.state == "new")
        .map(|i| i.id.clone())
        .collect()
}

fn mode_picks(modes: &[String], cx: &App) -> Vec<Pick> {
    modes
        .iter()
        .map(|mode| Pick {
            value: mode.clone().into(),
            label: mode_label(mode, cx),
            disabled: false,
        })
        .collect()
}

fn mode_label(mode: &str, cx: &App) -> SharedString {
    let key = if mode == "append" {
        space::ADE_PORT_APPEND_STATUS
    } else {
        space::ADE_PORT_REPLACE_STATUS
    };
    t(cx, key, &[]).into()
}

fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

fn data_line(body: String) -> Div {
    kira_ui::controls::data_text(body).min_w_0()
}

fn notes(notes: &[String]) -> Option<AnyElement> {
    (!notes.is_empty()).then(|| {
        column(Space::S1)
            .min_w_0()
            .children(notes.iter().map(|n| div().child(text(n.clone()))))
            .into_any_element()
    })
}

/// What an apply or a restore did. An import hides the written list: those are Kira's own settings
/// and context.
fn outcome(result: &PortResult, show_written: bool, cx: &App) -> AnyElement {
    let section = |title: String, id: &'static str, lines: Vec<String>| {
        let list = kira_ui::column(Space::S0)
            .min_w_0()
            .children(lines.into_iter().map(data_line));
        column(Space::S1)
            .min_w_0()
            .child(muted(title))
            .child(mark(id, list))
    };
    let mut body = column(Space::S5)
        .min_w_0()
        .child(muted(t(cx, common::DONE_STATUS, &[])));
    if show_written && !result.written.is_empty() {
        let title = t(cx, space::ADE_PORT_WRITTEN_LABEL, &[]);
        body = body.child(section(title, "ade-port-written", result.written.clone()));
    }
    if !result.backups.is_empty() {
        let title = t(cx, space::ADE_PORT_BACKUPS_LABEL, &[]);
        let lines = result.backups.iter().map(|p| file_name(p).to_owned());
        body = body.child(section(title, "ade-port-backups", lines.collect()));
    }
    if !result.servers.is_empty() {
        let title = t(cx, space::ADE_PORT_SERVERS_TITLE, &[]);
        let lines = result.servers.iter().map(|s| match s.detail.is_empty() {
            true => format!("{} {}", s.name, s.outcome),
            false => format!("{} {}: {}", s.name, s.outcome, s.detail),
        });
        body = body.child(section(title, "ade-port-servers", lines.collect()));
    }
    if !result.secrets.is_empty() {
        let title = t(cx, space::ADE_PORT_SAVED_SECRETS_LABEL, &[]);
        body = body.child(section(title, "ade-port-secrets", result.secrets.clone()));
    }
    body = body.children(notes(&result.notes));
    mark("ade-port-result", body).into_any_element()
}
