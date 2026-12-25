//! The DataGrip import of one window: pick a project, review its data sources, import the checked
//! ones. Nothing is written before Import, and no password is read here.

use kira_ui::Height;
use kira_ui::IconSize;
use kira_ui::KiraStyle as _;
use kira_ui::Space;
use kira_ui::Width;
use kira_ui::controls::muted;
use kira_ui::overlay::DelayedTooltip as _;
use std::collections::HashSet;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, Styled as _, Subscription, Window, div,
};
use kira_core::behaviour::action::AsyncAction;
use kira_core::per_window::PerWindow;
use kira_core::text::t;
use kira_core::view::dialog_host::framed;
use kira_i18n::Arg;
use kira_i18n::format::join_sentences;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, studio};
use kira_query::client;
use kira_studio::Connections;
use kira_ui::controls::{
    AlertVariant, BadgeVariant, ButtonSize, ButtonVariant, action_button, alert, badge,
};
use kira_ui::forms::form_checkbox;
use kira_ui::icon::engine_icon;
use kira_ui::overlay::{DialogSize, tooltip};
use kira_wire::bridge::{
    DATA_GRIP_SERVICE_IMPORT, DATA_GRIP_SERVICE_SCAN, DataGripImportArgs, DataGripScanArgs,
    FILES_SERVICE_CHOOSE_FOLDER, FilesChooseFolderArgs,
};
use kira_wire::datagrip::{PasswordOutlook, Preview, PreviewRow, Report, ReportRow};

use crate::dialogs::Layered;
use crate::paint::{colours, icon, mark, text};

/// The label of a reason code, which a report row and a preview row share.
fn reason(code: &str) -> Option<Message> {
    Some(match code {
        "unsupported-engine" => studio::PROJECT_DATA_GRIP_IMPORT_REASON_UNSUPPORTED_ENGINE_LABEL,
        "unrepresentable-url" => studio::PROJECT_DATA_GRIP_IMPORT_REASON_UNREPRESENTABLE_URL_LABEL,
        "sqlite-path-not-absolute" => {
            studio::PROJECT_DATA_GRIP_IMPORT_REASON_SQLITE_PATH_NOT_ABSOLUTE_LABEL
        }
        "no-jdbc-url" => studio::PROJECT_DATA_GRIP_IMPORT_REASON_NO_URL_LABEL,
        "password-not-saved" => studio::PROJECT_DATA_GRIP_IMPORT_OUTLOOK_NOT_SAVED_LABEL,
        "password-not-found" => studio::PROJECT_DATA_GRIP_IMPORT_REASON_PASSWORD_NOT_FOUND_LABEL,
        "credential-store-not-found" => {
            studio::PROJECT_DATA_GRIP_IMPORT_REASON_STORE_NOT_FOUND_LABEL
        }
        "credential-store-unsupported" => {
            studio::PROJECT_DATA_GRIP_IMPORT_OUTLOOK_STORE_UNSUPPORTED_LABEL
        }
        "credential-store-locked" => studio::PROJECT_DATA_GRIP_IMPORT_REASON_STORE_LOCKED_LABEL,
        "secret-storage-unavailable" => {
            studio::PROJECT_DATA_GRIP_IMPORT_REASON_SECRET_STORAGE_UNAVAILABLE_LABEL
        }
        _ => return None,
    })
}

fn with_detail(first: String, second: String, cx: &App) -> String {
    t(
        cx,
        common::WITH_DETAIL_LABEL,
        &[("first", first.into()), ("second", second.into())],
    )
}

fn skip_label(row: &PreviewRow, cx: &App) -> String {
    if row.skip_reason == "unsupported-engine" {
        let driver = Some(row.skip_detail.as_str())
            .filter(|d| !d.is_empty())
            .unwrap_or("?");
        return t(
            cx,
            studio::PROJECT_DATA_GRIP_IMPORT_SKIP_UNSUPPORTED_DRIVER_LABEL,
            &[("driver", driver.to_owned().into())],
        );
    }
    let Some(message) = reason(&row.skip_reason) else {
        return if row.skip_detail.is_empty() {
            t(
                cx,
                studio::PROJECT_DATA_GRIP_IMPORT_SKIP_NOT_IMPORTABLE_LABEL,
                &[],
            )
        } else {
            row.skip_detail.clone()
        };
    };
    let label = t(cx, message, &[]);
    if row.skip_reason == "sqlite-path-not-absolute" {
        with_detail(label, row.skip_detail.clone(), cx)
    } else {
        label
    }
}

/// `error` is `<code>: <detail>` or a bare code; an unknown code shows as written.
fn error_label(error: &str, cx: &App) -> String {
    let (code, detail) = error.split_once(": ").unwrap_or((error, ""));
    match reason(code) {
        None => error.to_owned(),
        Some(message) if detail.is_empty() => t(cx, message, &[]),
        Some(message) => with_detail(t(cx, message, &[]), detail.to_owned(), cx),
    }
}

fn outlook(value: &PasswordOutlook) -> (Message, BadgeVariant) {
    match value.0.as_ref() {
        "will-attempt" => (
            studio::PROJECT_DATA_GRIP_IMPORT_OUTLOOK_WILL_ATTEMPT_LABEL,
            BadgeVariant::Ok,
        ),
        "from-url" => (
            studio::PROJECT_DATA_GRIP_IMPORT_OUTLOOK_FROM_URL_LABEL,
            BadgeVariant::Ok,
        ),
        "store-unsupported" => (
            studio::PROJECT_DATA_GRIP_IMPORT_OUTLOOK_STORE_UNSUPPORTED_LABEL,
            BadgeVariant::Error,
        ),
        _ => (
            studio::PROJECT_DATA_GRIP_IMPORT_OUTLOOK_NOT_SAVED_LABEL,
            BadgeVariant::Warn,
        ),
    }
}

fn outcome(row: &ReportRow, cx: &App) -> (String, BadgeVariant) {
    let noted = |message: Message| {
        t(
            cx,
            message,
            &[("reason", error_label(&row.error, cx).into())],
        )
    };
    if !row.created {
        let label = noted(studio::PROJECT_DATA_GRIP_IMPORT_OUTCOME_NOT_CREATED_LABEL);
        (label, BadgeVariant::Error)
    } else if row.password_imported {
        let message = studio::PROJECT_DATA_GRIP_IMPORT_OUTCOME_CREATED_WITH_PASSWORD_LABEL;
        (t(cx, message, &[]), BadgeVariant::Ok)
    } else if !row.error.is_empty() {
        let label = noted(studio::PROJECT_DATA_GRIP_IMPORT_OUTCOME_CREATED_WITH_NOTE_LABEL);
        (label, BadgeVariant::Warn)
    } else {
        (t(cx, common::CREATED_LABEL, &[]), BadgeVariant::Ok)
    }
}

/// A connection with the same name and address is already there.
fn already_imported(row: &PreviewRow, connections: &Connections) -> bool {
    connections.records().iter().any(|r| {
        r.name == row.name && r.host == row.host && r.port == row.port && r.database == row.database
    })
}

fn count_arg(count: usize) -> Arg {
    Arg::Count(i64::try_from(count).unwrap_or(i64::MAX))
}

pub(crate) struct DatagripImport {
    connections: Entity<Connections>,
    /// A scan answered: the dialog shows its preview or report.
    shown: bool,
    path: String,
    preview: Option<Preview>,
    selected: HashSet<String>,
    report: Option<Report>,
    pick: AsyncAction,
    scan: AsyncAction,
    confirm: AsyncAction,
    top: bool,
    _subscription: Subscription,
}

impl DatagripImport {
    pub(crate) fn of(window_key: &str, cx: &mut App) -> Entity<Self> {
        let connections = Connections::shared(cx);
        PerWindow::of(window_key, cx, move |cx: &mut Context<Self>| Self {
            _subscription: cx.observe(&connections, |_, _, cx| cx.notify()),
            connections,
            shown: false,
            path: String::new(),
            preview: None,
            selected: HashSet::new(),
            report: None,
            pick: AsyncAction::default(),
            scan: AsyncAction::default(),
            confirm: AsyncAction::default(),
            top: true,
        })
    }

    /// A failed pick or scan opens the dialog on its error, else it would look cancelled.
    pub(crate) fn open(&self) -> bool {
        self.shown || self.pick.error().is_some() || self.scan.error().is_some()
    }

    pub(crate) fn picking(&self) -> bool {
        self.pick.pending() || self.scan.pending()
    }

    /// Asks for a project folder, then scans it.
    pub(crate) fn choose(&mut self, cx: &mut Context<Self>) {
        if self.picking() {
            return;
        }
        self.confirm.reset();
        self.scan.reset();
        let title = t(cx, studio::START_IMPORT_DATA_GRIP_LABEL, &[]);
        let args = FilesChooseFolderArgs { title };
        self.pick.run(
            cx,
            |this| &mut this.pick,
            |cx| client::call(FILES_SERVICE_CHOOSE_FOLDER, (args,), cx).wait(),
            |chosen, this, cx| {
                if let Some(path) = kira_core::folder::picked(chosen) {
                    this.read(path, cx);
                }
            },
        );
    }

    fn read(&mut self, path: String, cx: &mut Context<Self>) {
        let args = DataGripScanArgs { path: path.clone() };
        self.scan.run(
            cx,
            |this| &mut this.scan,
            |cx| client::call(DATA_GRIP_SERVICE_SCAN, (args,), cx).wait(),
            |preview, this, cx| {
                // A probable re-import starts unchecked.
                let held = this.connections.read(cx);
                this.selected = preview
                    .rows
                    .iter()
                    .filter(|r| r.importable && !already_imported(r, held))
                    .map(|r| r.uuid.clone())
                    .collect();
                this.path = path;
                this.preview = Some(preview);
                this.report = None;
                this.shown = true;
            },
        );
    }

    fn import(&mut self, cx: &mut Context<Self>) {
        if self.failed()
            || self.preview.is_none()
            || self.selected.is_empty()
            || self.confirm.pending()
        {
            return;
        }
        self.pick.reset();
        let selected_uuids = self
            .preview
            .iter()
            .flat_map(|p| &p.rows)
            .filter(|r| self.selected.contains(&r.uuid))
            .map(|r| r.uuid.clone())
            .collect();
        let args = DataGripImportArgs {
            path: self.path.clone(),
            selected_uuids,
        };
        self.confirm.run(
            cx,
            |this| &mut this.confirm,
            |cx| client::call(DATA_GRIP_SERVICE_IMPORT, (args,), cx).wait(),
            |report, this, _| this.report = Some(report),
        );
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        self.shown = false;
        self.path.clear();
        self.preview = None;
        self.selected.clear();
        self.report = None;
        self.pick.reset();
        self.scan.reset();
        self.confirm.abort();
        cx.notify();
    }

    /// The last pick or scan failed: what an earlier one read is not shown or imported.
    fn failed(&self) -> bool {
        self.pick.error().is_some() || self.scan.error().is_some()
    }

    fn preview_row(&self, row: &PreviewRow, cx: &mut Context<Self>) -> AnyElement {
        let uuid = row.uuid.clone();
        let mut line = div()
            .flex()
            .items_center()
            .gap_by(Space::S2)
            .tall(Height::ControlLg)
            .pad_x(Space::S3)
            .when(!row.importable, |el| {
                el.text_color(colours::FG_MUTED.hsla())
            });
        let mut check = div().w(IconSize::Md.px()).flex().justify_center();
        if row.importable {
            let this = cx.entity().downgrade();
            let id = uuid.clone();
            check = check.child(
                form_checkbox(
                    format!("datagrip-check-{uuid}"),
                    t(
                        cx,
                        common::ACTION_SELECT_ITEM_ARIA,
                        &[("name", row.name.clone().into())],
                    ),
                )
                .bare()
                .checked(self.selected.contains(&uuid))
                .on_change(move |on, _, cx| {
                    this.update(cx, |this, cx| {
                        if on {
                            this.selected.insert(id.clone());
                        } else {
                            this.selected.remove(&id);
                        }
                        cx.notify();
                    })
                    .ok();
                }),
            );
        }
        let brand = match engine_icon(&row.kind).filter(|_| row.importable) {
            Some(engine) => engine.size(15.0).into_any_element(),
            None => div()
                .text_color(colours::FG_SUBTLE.hsla())
                .child(icon("circle-slash").sized(IconSize::Sm))
                .into_any_element(),
        };
        line = line.child(check).child(brand).child(
            div()
                .min_w_0()
                .max_wide(Width::W56)
                .truncate()
                .child(text(row.name.clone())),
        );
        if row.importable {
            let mut address = match (&row.host, row.port) {
                (Some(host), Some(port)) => format!("{host}:{port}"),
                (Some(host), None) => host.clone(),
                _ => String::new(),
            };
            if let Some(database) = row.database.as_deref().filter(|d| !d.is_empty()) {
                address = format!("{address}/{database}");
            }
            line = line.child(muted(address));
            if let Some(user) = row.username.clone().filter(|u| !u.is_empty()) {
                line = line.child(muted(user));
            }
            if already_imported(row, self.connections.read(cx)) {
                let tip = t(
                    cx,
                    studio::PROJECT_DATA_GRIP_IMPORT_BADGE_DUPLICATE_TOOLTIP,
                    &[],
                );
                line = line.child(
                    div()
                        .id("duplicate")
                        .delayed_tooltip(tooltip(tip, None))
                        .child(
                            badge("datagrip-row-duplicate")
                                .variant(BadgeVariant::Warn)
                                .label(t(
                                    cx,
                                    studio::PROJECT_DATA_GRIP_IMPORT_BADGE_DUPLICATE_LABEL,
                                    &[],
                                )),
                        ),
                );
            }
            line = line.child(div().flex_1());
            if !row.password_outlook.0.is_empty() {
                let (label, variant) = outlook(&row.password_outlook);
                line = line.child(badge("datagrip-row-outlook").variant(variant).label(t(
                    cx,
                    label,
                    &[],
                )));
            }
        } else {
            line = line
                .child(div().flex_1())
                .child(mark("datagrip-row-skip-reason", muted(skip_label(row, cx))));
        }
        for code in &row.warnings {
            let label = match code.as_str() {
                "name-truncated" => t(
                    cx,
                    studio::PROJECT_DATA_GRIP_IMPORT_WARNING_NAME_TRUNCATED_LABEL,
                    &[],
                ),
                "ssh-tunnel-dropped" => t(
                    cx,
                    studio::PROJECT_DATA_GRIP_IMPORT_WARNING_SSH_TUNNEL_DROPPED_LABEL,
                    &[],
                ),
                _ => code.clone(),
            };
            line = line.child(
                div()
                    .id(gpui::SharedString::from(code.clone()))
                    .delayed_tooltip(tooltip(label, None))
                    .text_color(colours::WARN.hsla())
                    .child(icon("warning").sized(IconSize::Xs)),
            );
        }
        mark(format!("datagrip-row-{uuid}"), line)
            .flag("importable", row.importable)
            .into_any_element()
    }

    fn review(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = Vec::new();
        let storage = self.connections.read(cx).secret_storage();
        if let Some(storage) = storage.filter(|s| !s.available) {
            let message = storage.reason.clone().unwrap_or_else(|| {
                t(
                    cx,
                    studio::PROJECT_DATA_GRIP_IMPORT_SECRETS_UNAVAILABLE_BODY,
                    &[],
                )
            });
            out.push(
                mark(
                    "datagrip-secrets-unavailable",
                    alert(AlertVariant::Warn).child(text(message)),
                )
                .into_any_element(),
            );
        }
        let error = self
            .pick
            .error()
            .or_else(|| self.scan.error())
            .or_else(|| self.confirm.error());
        if let Some(error) = error {
            out.push(
                mark(
                    "datagrip-import-error",
                    alert(AlertVariant::Error).child(text(error.to_owned())),
                )
                .into_any_element(),
            );
        }
        if let Some(preview) = self.preview.as_ref().filter(|_| !self.failed()) {
            let mut rows: Vec<AnyElement> = preview
                .rows
                .iter()
                .map(|row| self.preview_row(row, cx))
                .collect();
            if rows.is_empty() {
                let empty = t(cx, studio::PROJECT_DATA_GRIP_IMPORT_ROWS_EMPTY, &[]);
                rows.push(div().child(text(empty)).into_any_element());
            }
            out.push(
                mark(
                    "datagrip-preview-rows",
                    div().flex().flex_col().children(rows),
                )
                .into_any_element(),
            );
        }
        out
    }

    fn results(&self, report: &Report, cx: &App) -> Vec<AnyElement> {
        let created = report.rows.iter().filter(|r| r.created).count();
        let failed = report.rows.len() - created;
        let passwords = report.rows.iter().filter(|r| r.password_imported).count();
        let mut parts = vec![t(
            cx,
            studio::PROJECT_DATA_GRIP_IMPORT_SUMMARY_CREATED_BODY,
            &[
                ("created", count_arg(created)),
                ("count", count_arg(report.rows.len())),
            ],
        )];
        if passwords > 0 {
            parts.push(t(
                cx,
                studio::PROJECT_DATA_GRIP_IMPORT_SUMMARY_PASSWORDS_BODY,
                &[("count", count_arg(passwords))],
            ));
        }
        if failed > 0 {
            parts.push(t(
                cx,
                studio::PROJECT_DATA_GRIP_IMPORT_SUMMARY_FAILED_BODY,
                &[("count", count_arg(failed))],
            ));
        }
        let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
        let tone = if failed > 0 {
            AlertVariant::Warn
        } else {
            AlertVariant::Info
        };
        let summary = mark(
            "datagrip-report-summary",
            alert(tone).child(text(join_sentences(&parts))),
        );
        let rows = report.rows.iter().map(|row| {
            let (label, variant) = outcome(row, cx);
            let (glyph, colour) = if row.created {
                ("check", colours::OK)
            } else {
                ("error", colours::ERROR)
            };
            let line = div()
                .flex()
                .items_center()
                .gap_by(Space::S2)
                .tall(Height::ControlLg)
                .pad_x(Space::S3)
                .child(
                    div()
                        .text_color(colour.hsla())
                        .child(icon(glyph).sized(IconSize::Sm)),
                )
                .child(
                    div()
                        .min_w_0()
                        .max_wide(Width::W56)
                        .truncate()
                        .child(text(row.name.clone())),
                )
                .child(div().flex_1())
                .child(
                    badge("datagrip-report-row-outcome")
                        .variant(variant)
                        .label(label),
                );
            mark(format!("datagrip-report-row-{}", row.uuid), line)
        });
        vec![
            summary.into_any_element(),
            mark(
                "datagrip-report-rows",
                div().flex().flex_col().children(rows),
            )
            .into_any_element(),
        ]
    }
}

impl Layered for DatagripImport {
    fn top(&mut self) -> &mut bool {
        &mut self.top
    }
}

impl Render for DatagripImport {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = if self.report.is_some() {
            studio::PROJECT_DATA_GRIP_IMPORT_REPORT_TITLE
        } else {
            studio::PROJECT_DATA_GRIP_IMPORT_DIALOG_TITLE
        };
        let close = cx.entity().downgrade();
        let mut view = framed("datagrip-import-dialog", t(cx, title, &[]), cx)
            .size(DialogSize::Xl)
            .fixed_height(true)
            .top(self.top)
            .close_testid("datagrip-import-dialog-close")
            .on_close(move |_, cx| {
                close.update(cx, |this, cx| this.close(cx)).ok();
            });
        if let Some(report) = self.report.as_ref().filter(|_| !self.failed()) {
            for item in self.results(report, cx) {
                view = view.body(item);
            }
            return view;
        }
        for item in self.review(cx) {
            view = view.body(item);
        }
        view = view.footer(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .child(text(self.path.clone())),
        );
        if self.preview.is_none() || self.failed() {
            let choose = cx.listener(|this, _: &(), _, cx| this.choose(cx));
            view = view.footer(
                action_button("datagrip-import-choose-another")
                    .label(t(
                        cx,
                        studio::PROJECT_DATA_GRIP_IMPORT_CHOOSE_ANOTHER_LABEL,
                        &[],
                    ))
                    .variant(ButtonVariant::Dialog)
                    .size(ButtonSize::KiraLg)
                    .pending(self.picking())
                    .on_press(move |window, cx| choose(&(), window, cx)),
            );
        }
        let import = cx.listener(|this, _: &(), _, cx| this.import(cx));
        view.footer(
            action_button("datagrip-import-confirm")
                .label(t(
                    cx,
                    studio::PROJECT_DATA_GRIP_IMPORT_IMPORT_LABEL,
                    &[("count", count_arg(self.selected.len()))],
                ))
                .variant(ButtonVariant::DialogPrimary)
                .size(ButtonSize::KiraLg)
                .disabled(self.selected.is_empty())
                .pending(self.confirm.pending())
                .on_press(move |window, cx| import(&(), window, cx)),
        )
    }
}
