//! The app update's dialog: checking, up to date, a failed check, ready to install, installing and
//! a failed install, from [`AppUpdate`] and the window's [`UpdateDialog`].

use gpui::{
    App, AppContext as _, Context, Entity, Global, IntoElement, ParentElement as _, Render,
    SharedString, Window, div,
};
use kira_i18n::messages::catalog::{common, workbench};
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button};
use kira_ui::mark::{mark, text};
use kira_ui::overlay::DialogSize;

use super::PRODUCT;
use super::dialog_host::{SubmitFooter, framed, primary_button, submits};
use super::layers::{LayerHost, Opens};
use crate::dialogs::confirm::Tone;
use crate::stores::Shared;
use crate::text::t;
use crate::update::{AppUpdate, UpdateDialog};

/// Where the dialog is, from the flags of both. Order is the web's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Installing,
    Checking,
    CheckFailed,
    UpToDate,
    InstallFailed,
    Ready,
}

pub fn step(update: &AppUpdate, dialog: &UpdateDialog) -> Step {
    if update.installing() {
        Step::Installing
    } else if dialog.checking() {
        Step::Checking
    } else if dialog.check_error().is_some() {
        Step::CheckFailed
    } else if dialog.check_requested() && !update.available() {
        Step::UpToDate
    } else if update.install_error().is_some() {
        Step::InstallFailed
    } else {
        Step::Ready
    }
}

pub type UpdateView = LayerHost<UpdateDialog>;

impl Opens for UpdateDialog {
    fn is_open(&self) -> bool {
        self.is_open()
    }
}

fn line(id: &'static str, message: String) -> impl IntoElement {
    mark(id, div().child(text(message)))
}

impl Render for UpdateView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let window_dialog = self.model.read(cx);
        if !window_dialog.is_open() {
            return div().into_any_element();
        }
        let update = window_dialog.update().clone();
        let state = update.read(cx);
        let app = || ("app", PRODUCT.into());
        let step = step(state, window_dialog);
        let (current, target) = (state.current_version().to_owned(), state.target_version());
        let log = state.install_log_path().to_owned();
        let title = t(cx, workbench::UPDATE_DIALOG_TITLE, &[app()]);
        let mut view = framed("update-dialog", title, cx)
            .size(DialogSize::Sm)
            .top(self.slot.is_top(&self.layers, cx));
        let later = self.model.clone();
        // Escape and the X mean Later, except while installing.
        if step != Step::Installing {
            view = view.on_close(move |_, cx| later.update(cx, |u, cx| u.later(cx)));
        }
        let body: Vec<gpui::AnyElement> = match step {
            Step::Installing => vec![
                line(
                    "update-dialog-installing",
                    t(
                        cx,
                        workbench::UPDATE_INSTALLING_BODY,
                        &[app(), ("version", target.into())],
                    ),
                )
                .into_any_element(),
            ],
            Step::Checking => vec![
                line(
                    "update-dialog-checking",
                    t(cx, workbench::UPDATE_CHECKING_STATUS, &[]),
                )
                .into_any_element(),
            ],
            Step::CheckFailed => vec![
                line(
                    "update-dialog-check-error",
                    window_dialog.check_error().unwrap_or_default().to_owned(),
                )
                .into_any_element(),
            ],
            Step::UpToDate => vec![
                line(
                    "update-dialog-up-to-date",
                    t(
                        cx,
                        workbench::UPDATE_UP_TO_DATE_BODY,
                        &[app(), ("current", current.clone().into())],
                    ),
                )
                .into_any_element(),
            ],
            Step::InstallFailed | Step::Ready => {
                let mut lines = vec![
                    line(
                        "update-dialog-versions",
                        t(
                            cx,
                            workbench::UPDATE_VERSIONS_BODY,
                            &[
                                app(),
                                ("target", target.into()),
                                ("current", current.clone().into()),
                            ],
                        ),
                    )
                    .into_any_element(),
                ];
                if state.stepped() {
                    lines.push(
                        line(
                            "update-dialog-step-note",
                            t(
                                cx,
                                workbench::UPDATE_STEP_NOTE_BODY,
                                &[app(), ("newest", state.newest_version().into())],
                            ),
                        )
                        .into_any_element(),
                    );
                }
                lines.push(
                    div()
                        .child(text(t(
                            cx,
                            workbench::UPDATE_EXPLAIN_BODY,
                            &[
                                app(),
                                ("folder", "/Applications".into()),
                                ("log", log.clone().into()),
                            ],
                        )))
                        .into_any_element(),
                );
                if let Some(error) = state.install_error() {
                    let details = t(
                        cx,
                        workbench::UPDATE_INSTALL_DETAILS_ERROR,
                        &[("log", log.into())],
                    );
                    lines.push(
                        line("update-dialog-error", format!("{error} {details}"))
                            .into_any_element(),
                    );
                }
                lines
            }
        };
        for part in body {
            view = view.body(part);
        }
        let dialog = self.model.clone();
        let install = matches!(step, Step::InstallFailed | Step::Ready).then(|| update.clone());
        let button = |id: &'static str, label: SharedString, variant: ButtonVariant| {
            action_button(id)
                .label(label)
                .variant(variant)
                .size(ButtonSize::KiraLg)
        };
        match step {
            Step::Installing => {
                view = view.footer(
                    button(
                        "update-dialog-cancel",
                        t(cx, common::ACTION_CANCEL_LABEL, &[]).into(),
                        ButtonVariant::Dialog,
                    )
                    .on_press(move |_, cx: &mut App| update.read(cx).cancel_install(cx)),
                );
            }
            Step::CheckFailed => {
                view = view.footer(
                    primary_button(
                        "update-dialog-retry",
                        t(cx, common::ACTION_RETRY_LABEL, &[]),
                        Tone::Primary,
                    )
                    .on_press(move |_, cx| dialog.update(cx, |d, cx| d.check_for_updates(cx))),
                );
            }
            Step::Checking | Step::UpToDate => {}
            Step::InstallFailed | Step::Ready => {
                let label = if step == Step::InstallFailed {
                    t(cx, common::ACTION_RETRY_LABEL, &[])
                } else {
                    t(cx, workbench::UPDATE_INSTALL_LABEL, &[])
                };
                view = SubmitFooter {
                    testid: "update-dialog-install".into(),
                    label: label.into(),
                    tone: Tone::Primary,
                    ready: true,
                    pending: false,
                }
                .on(
                    view,
                    move |_: &mut Self, _, cx| update.update(cx, |u, cx| u.install(cx)),
                    cx,
                );
            }
        }
        match install {
            None => view.into_any_element(),
            // The submit chord installs, as the web's.
            Some(update) => submits(
                view,
                move |_: &mut Self, _, cx| update.update(cx, |u, cx| u.install(cx)),
                cx,
            )
            .into_any_element(),
        }
    }
}

/// How often the update status is read.
const POLL: std::time::Duration = std::time::Duration::from_secs(3600);

/// Set once the first read and the hourly poll run.
struct Polling;

impl Global for Polling {}

/// The app's update state: one entity, made on first use. Needs the `Persisted` global.
pub fn shared(cx: &mut App) -> Entity<AppUpdate> {
    if let Some(update) = Shared::try_get(cx) {
        return update;
    }
    let update = cx.new(|cx| {
        let mut update = AppUpdate::default();
        update.load_dismissed(cx);
        update
    });
    Shared::install(update.clone(), cx);
    update
}

/// [`shared`], with its first read and hourly poll started: once, by the first main window.
pub fn ensure_poll(cx: &mut App) -> Entity<AppUpdate> {
    let update = shared(cx);
    if cx.has_global::<Polling>() {
        return update;
    }
    cx.set_global(Polling);
    update.update(cx, |update, cx| update.refresh_status(cx));
    let polled = update.downgrade();
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(POLL).await;
            if polled
                .update(cx, |update, cx| update.refresh_status(cx))
                .is_err()
            {
                return;
            }
        }
    })
    .detach();
    update
}
