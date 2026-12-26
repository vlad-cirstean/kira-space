//! Objects of a bucket: the upload dialog, the download and the upload's content type.

use gpui::prelude::*;
use gpui::{App, Context, Empty, Entity, EntityId, Subscription, Task, Window, div};
use gpui_component::input::InputState;
use kira_core::behaviour::action::{AsyncAction, held};
use kira_core::behaviour::content_type::content_type_for;
use kira_core::dialogs::confirm::Tone;
use kira_core::tabs::store::TabsStore;
use kira_core::view::dialog_host::{framed, guarded, submit_footer_without_chip, submits};
use kira_core::view::layers::{HostLayers, LayerSlot};
use kira_i18n::format::bytes;
use kira_i18n::messages::catalog::{common, studio};
use kira_query::client::{self, CallError};
use kira_query::error::error_text;
use kira_studio::api::template::encode_component;
use kira_studio::committed;
use kira_studio::data;
use kira_studio::engine::EngineError;
use kira_studio::objects::{Upload, Uploads};
use kira_studio::path;
use kira_ui::controls::error_alert;
use kira_ui::controls::{ButtonVariant, action_button, muted_sm};
use kira_ui::forms::{field, form_input};
use kira_ui::mark;
use kira_ui::{Space, column};
use kira_wire::bridge::{
    ChosenFile, FILES_SERVICE_CHOOSE_OPEN, FILES_SERVICE_CHOOSE_SAVE, FilesChooseOpenArgs,
    FilesChooseSaveArgs,
};
use kira_wire::model::MutationRowOp;

use crate::view::{self, row_values, say};

/// Asks where to save the object at `path`, then streams it there. `failed` gets the outcome.
pub(crate) fn download<V: 'static>(
    tab_id: String,
    connection_id: String,
    path: String,
    failed: fn(&mut V, Option<String>),
    cx: &mut Context<V>,
) {
    let args = FilesChooseSaveArgs {
        default_name: path::tail(&path).map_or_else(String::new, |(_, name)| name),
    };
    let chosen = client::call(FILES_SERVICE_CHOOSE_SAVE, (args,), cx);
    cx.spawn(async move |this, cx| {
        let outcome = match chosen.wait().await {
            Err(error) => Some(error_text(&error)),
            Ok(chosen) => {
                let dest = chosen.file_path.filter(|p| !p.is_empty());
                let Some(dest) = dest.filter(|_| !chosen.canceled) else {
                    return;
                };
                let written = this.update(cx, |_, cx| {
                    data::object_download(&tab_id, &connection_id, &path, &dest, cx)
                });
                let Ok(written) = written else { return };
                written.await.err().map(|e| e.message)
            }
        };
        this.update(cx, |view, cx| {
            failed(view, outcome);
            cx.notify();
        })
        .ok();
    })
    .detach();
}

/// Shows the upload dialog of a window while a surface asks for one.
pub(crate) struct UploadHost {
    uploads: Entity<Uploads>,
    tabs: Entity<TabsStore>,
    dialog: Option<Entity<UploadDialog>>,
    layers: HostLayers,
    layer: LayerSlot,
    _subscription: Subscription,
}

impl UploadHost {
    pub(crate) fn new(
        uploads: Entity<Uploads>,
        tabs: Entity<TabsStore>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscription = cx.observe_in(&uploads, window, |host, _, window, cx| {
            host.follow(window, cx);
        });
        Self {
            uploads,
            tabs,
            dialog: None,
            layers: HostLayers::of(window, cx),
            layer: LayerSlot::default(),
            _subscription: subscription,
        }
    }

    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.uploads.read(cx).open.clone() {
            Some(upload) if self.dialog.is_none() => {
                let (uploads, tabs) = (self.uploads.clone(), self.tabs.clone());
                self.dialog =
                    Some(cx.new(|cx| UploadDialog::new(upload, uploads, tabs, window, cx)));
            }
            Some(_) => {}
            None => self.dialog = None,
        }
        cx.notify();
    }
}

impl Render for UploadHost {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shown = self.dialog.is_some();
        self.layers.sync(&mut self.layer, shown, window, cx);
        let top = self.layers.is_top(&self.layer, cx);
        match &self.dialog {
            Some(dialog) => {
                // Only the top dialog holds the focus: the discard question opens over this one.
                dialog.update(cx, |dialog, _| dialog.top = top);
                dialog.clone().into_any_element()
            }
            None => Empty.into_any_element(),
        }
    }
}

struct UploadDialog {
    upload: Upload,
    uploads: Entity<Uploads>,
    tabs: Entity<TabsStore>,
    chosen: Option<ChosenFile>,
    key: Entity<InputState>,
    content_type: Entity<InputState>,
    saving: AsyncAction,
    error: Option<String>,
    top: bool,
    /// Dropping it discards a file picked for a closed dialog.
    choosing: Option<Task<()>>,
}

impl UploadDialog {
    fn new(
        upload: Upload,
        uploads: Entity<Uploads>,
        tabs: Entity<TabsStore>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            upload,
            uploads,
            tabs,
            chosen: None,
            key: cx.new(|cx| InputState::new(window, cx)),
            content_type: cx.new(|cx| InputState::new(window, cx)),
            saving: AsyncAction::default(),
            error: None,
            top: true,
            choosing: None,
        }
    }

    fn choose(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let call = client::call(
            FILES_SERVICE_CHOOSE_OPEN,
            (FilesChooseOpenArgs::default(),),
            cx,
        );
        let handle = window.window_handle();
        self.choosing = Some(cx.spawn(async move |this, cx| {
            let chosen = call.wait().await;
            handle
                .update(cx, |_, window, cx| {
                    this.update(cx, |view, cx| match chosen {
                        Ok(c) if !c.canceled => view.picked(c.file, window, cx),
                        Ok(_) => {}
                        Err(error) => {
                            view.error = Some(error_text(&error));
                            cx.notify();
                        }
                    })
                    .ok();
                })
                .ok();
        }));
    }

    /// The key defaults to the file's name under the container's prefixes.
    fn picked(&mut self, file: Option<ChosenFile>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(file) = file else { return };
        let mut key: String = self
            .upload
            .container
            .split('/')
            .filter_map(|segment| segment.strip_prefix("prefix:"))
            .map(|name| format!("{}/", path::decode(name)))
            .collect();
        key.push_str(&file.name);
        self.key
            .update(cx, |input, cx| input.set_value(key, window, cx));
        self.content_type.update(cx, |input, cx| {
            input.set_value(content_type_for(&file.name), window, cx);
        });
        self.chosen = Some(file);
        self.error = None;
        cx.notify();
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        let key = self.key.read(cx).value().trim().to_owned();
        let Some(file) = &self.chosen else { return };
        if key.is_empty() || self.saving.pending() {
            return;
        }
        let connection_id = self.upload.connection_id.clone();
        if self.upload.from_listing && !view::connected(&connection_id, cx) {
            let lost = say(studio::COMMON_CONNECTION_LOST_ERROR, cx);
            self.error = Some(lost.to_string());
            cx.notify();
            return;
        }
        let content = self.content_type.read(cx).value().trim().to_owned();
        let content = if content.is_empty() {
            "application/octet-stream".to_owned()
        } else {
            content
        };
        let op = MutationRowOp {
            kind: "insert".to_owned(),
            values: Some(row_values(&[
                ("_key", &key),
                ("$file", &file.path),
                ("$contentType", &content),
            ])),
            ..MutationRowOp::default()
        };
        self.error = None;
        let container = self.upload.container.clone();
        let by = cx.entity_id();
        let ops = std::slice::from_ref(&op);
        let reply = committed::mutate(by, "", &connection_id, &container, ops, None, cx);
        let tabs = self.tabs.clone();
        // The object is there whether or not the dialog still is.
        let landed = move |reply: &Result<Result<i64, EngineError>, CallError>, cx: &mut App| {
            if matches!(reply, Ok(Ok(_))) {
                uploaded(by, &connection_id, &container, &key, &tabs, cx);
            }
        };
        self.saving.run(
            cx,
            |view: &mut Self| &mut view.saving,
            |cx| held(cx, reply, landed),
            |reply, view, cx| match reply {
                Ok(_) => view.uploads.update(cx, Uploads::close),
                Err(error) => view.error = Some(error.message),
            },
        );
    }
}

/// The listing re-reads and the new object opens in a tab of its own.
fn uploaded(
    by: EntityId,
    connection_id: &str,
    container: &str,
    key: &str,
    tabs: &Entity<TabsStore>,
    cx: &mut App,
) {
    let bucket = container.split('/').next().unwrap_or(container);
    let path = format!("{bucket}/object:{}", encode_component(key));
    // An upload may overwrite an object a tab already shows.
    let (at, object) = (connection_id.to_owned(), vec![path.clone()]);
    committed::changed(by, at, object, None, cx);
    crate::view::open_tab(
        tabs,
        crate::keyvalue::KIND.to_owned(),
        connection_id.to_owned(),
        path,
        cx,
    );
}

impl Render for UploadDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity();
        let choose = view;
        let choose = action_button("upload-choose-file")
            .label(say(studio::HTTP_BODY_CHOOSE_FILE_LABEL, cx))
            .variant(ButtonVariant::Dialog)
            .on_press(move |window, cx| {
                choose.update(cx, |view, cx| view.choose(window, cx));
            });
        let mut body = column(Space::S5).child(div().flex().child(choose));
        if let Some(file) = &self.chosen {
            let line = format!("{} ({})", file.name, bytes(file.size as f64));
            body = body
                .child(mark("upload-chosen-file", muted_sm(line)))
                .child(
                    field(say(common::FIELD_KEY_LABEL, cx)).child(
                        form_input("upload-key", &self.key)
                            .label(say(common::FIELD_KEY_LABEL, cx))
                            .font_data(),
                    ),
                )
                .child(
                    field(say(studio::HTTP_BODY_CONTENT_TYPE_PLACEHOLDER, cx)).child(
                        form_input("upload-content-type", &self.content_type)
                            .label(say(studio::HTTP_BODY_CONTENT_TYPE_PLACEHOLDER, cx))
                            .font_data(),
                    ),
                );
        }
        body = body.children(error_alert("upload-error", self.error.clone()));
        let ready = self.chosen.is_some() && !self.key.read(cx).value().trim().is_empty();
        let send = |view: &mut Self, _: &mut Window, cx: &mut Context<Self>| view.submit(cx);
        let surface = framed(
            "upload-dialog",
            say(studio::KEY_VALUE_UPLOAD_TOOLTIP, cx),
            cx,
        )
        .close_testid("upload-close")
        .dirty(self.chosen.is_some())
        .top(self.top)
        .body(body);
        let button = (
            "upload-submit",
            say(studio::UPLOAD_SUBMIT_LABEL, cx).to_string(),
            Tone::Primary,
        );
        let pending = self.saving.pending();
        let surface = guarded(
            submit_footer_without_chip(surface, button, ready, pending, send, cx),
            |view: &mut Self, _, cx| view.uploads.update(cx, Uploads::close),
            cx,
        );
        submits(surface, send, cx)
    }
}
