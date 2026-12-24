//! Objects of a bucket: the upload dialog, the download and the upload's content type.

use gpui::prelude::*;
use gpui::{Context, Empty, Entity, Subscription, Task, Window, div};
use gpui_component::input::InputState;
use kira_core::tabs::OpenTab;
use kira_core::tabs::store::TabsStore;
use kira_core::view::confirm::ask_discard;
use kira_core::view::layers::{HostLayers, LayerSlot};
use kira_i18n::format::bytes;
use kira_i18n::messages::catalog::{common, studio};
use kira_query::client;
use kira_query::error::error_text;
use kira_studio::api::template::encode_component;
use kira_studio::data;
use kira_studio::objects::{Upload, Uploads};
use kira_studio::path;
use kira_ui::controls::{AlertVariant, ButtonVariant, action_button, alert};
use kira_ui::forms::form_input;
use kira_ui::overlay::dialog;
use kira_ui::{mark, text};
use kira_wire::bridge::{
    ChosenFile, FILES_SERVICE_CHOOSE_OPEN, FILES_SERVICE_CHOOSE_SAVE, FilesChooseOpenArgs,
    FilesChooseSaveArgs,
};
use kira_wire::model::MutationRowOp;

use crate::committed;
use crate::view::{self, row_values, say};

/// The Content-Type a file name suggests; a miss is visible in the field.
fn content_type(name: &str) -> &'static str {
    const OTHER: &str = "application/octet-stream";
    let Some((_, extension)) = name.rsplit_once('.') else {
        return OTHER;
    };
    match extension.to_ascii_lowercase().as_str() {
        "txt" | "log" | "md" => "text/plain",
        "ts" => "text/plain",
        "csv" => "text/csv",
        "tsv" => "text/tab-separated-values",
        "htm" | "html" => "text/html",
        "css" => "text/css",
        "js" => "text/javascript",
        "json" => "application/json",
        "xml" => "application/xml",
        "yaml" | "yml" => "application/yaml",
        "pdf" => "application/pdf",
        "zip" => "application/zip",
        "gz" => "application/gzip",
        "tar" => "application/x-tar",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "webp" => "image/webp",
        "mp4" => "video/mp4",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        _ => OTHER,
    }
}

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
        match &self.dialog {
            Some(dialog) => dialog.clone().into_any_element(),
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
    saving: bool,
    error: Option<String>,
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
            saving: false,
            error: None,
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
            input.set_value(content_type(&file.name), window, cx);
        });
        self.chosen = Some(file);
        self.error = None;
        cx.notify();
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        let key = self.key.read(cx).value().trim().to_owned();
        let Some(file) = &self.chosen else { return };
        if key.is_empty() || self.saving {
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
        self.saving = true;
        self.error = None;
        let container = self.upload.container.clone();
        let reply = data::mutate(
            "",
            &connection_id,
            &container,
            std::slice::from_ref(&op),
            cx,
        );
        cx.spawn(async move |this, cx| {
            let reply = reply.await;
            this.update(cx, |view, cx| {
                view.saving = false;
                match reply {
                    Ok(_) => view.uploaded(&key, cx),
                    Err(error) => view.error = Some(error.message),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// The listing re-reads and the new object opens in a tab of its own.
    fn uploaded(&mut self, key: &str, cx: &mut Context<Self>) {
        let (connection_id, container) = (&self.upload.connection_id, &self.upload.container);
        committed::announce(connection_id, container, cx);
        let bucket = container.split('/').next().unwrap_or(container);
        let tab = OpenTab {
            kind: crate::keyvalue::KIND.to_owned(),
            connection_id: Some(connection_id.clone()),
            path: format!("{bucket}/object:{}", encode_component(key)),
            state: kira_wire::Json::Null,
            workspace_id: None,
            reuse: false,
            preview: false,
            preview_cohort: false,
            replace: None,
        };
        self.tabs.update(cx, |tabs, cx| {
            tabs.open(tab, cx);
        });
        self.uploads.update(cx, Uploads::close);
    }
}

impl Render for UploadDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity();
        let (choose, submit) = (view.clone(), view);
        let uploads = self.uploads.clone();
        let close = uploads.clone();
        let choose = action_button("upload-choose-file")
            .label(say(studio::HTTP_BODY_CHOOSE_FILE_LABEL, cx))
            .variant(ButtonVariant::Dialog)
            .on_press(move |window, cx| {
                choose.update(cx, |view, cx| view.choose(window, cx));
            });
        let mut body = div().flex().flex_col().items_start().gap_2().child(choose);
        if let Some(file) = &self.chosen {
            let line = format!("{} ({})", file.name, bytes(file.size as f64));
            body = body
                .child(mark("upload-chosen-file", div().child(text(line))))
                .child(form_input("upload-key", &self.key).label(say(common::FIELD_KEY_LABEL, cx)))
                .child(
                    form_input("upload-content-type", &self.content_type)
                        .label(say(studio::HTTP_BODY_CONTENT_TYPE_PLACEHOLDER, cx)),
                );
        }
        if let Some(error) = &self.error {
            let strip = alert(AlertVariant::Error).child(text(error.clone()));
            body = body.child(mark("upload-error", strip));
        }
        let ready = self.chosen.is_some() && !self.key.read(cx).value().trim().is_empty();
        let footer = action_button("upload-submit")
            .label(say(studio::UPLOAD_SUBMIT_LABEL, cx))
            .variant(ButtonVariant::DialogPrimary)
            .disabled(!ready || self.saving)
            .on_press(move |_, cx| submit.update(cx, Self::submit));
        dialog(
            "upload-dialog",
            say(studio::KEY_VALUE_UPLOAD_TOOLTIP, cx),
            say(common::ACTION_CLOSE_LABEL, cx),
        )
        .close_testid("upload-close")
        .dirty(self.chosen.is_some())
        .on_close(move |_, cx| close.update(cx, Uploads::close))
        .on_discard(move |window, cx| {
            let uploads = uploads.clone();
            ask_discard(window, cx, move |cx| {
                cx.defer(move |cx| uploads.update(cx, Uploads::close));
            });
        })
        .body(body)
        .footer(footer)
    }
}
