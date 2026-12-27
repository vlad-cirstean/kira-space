//! Upload into a bucket: the request a window's surfaces make and the menu item that makes it.

use gpui::{App, Context, Entity};
use kira_core::dialogs::context_menu::{Entry, MenuItem};
use kira_core::per_window::PerWindow;
use kira_core::stores::Shared;
use kira_core::text::t;
use kira_i18n::messages::catalog::studio;

use crate::Connections;

/// The container an upload fills.
#[derive(Clone)]
pub struct Upload {
    pub connection_id: String,
    pub container: String,
    /// Opened from a tab's listing: a connection dropped meanwhile refuses the upload.
    pub from_listing: bool,
}

/// The upload dialog of one window.
#[derive(Default)]
pub struct Uploads {
    pub open: Option<Upload>,
}

impl Uploads {
    pub fn of(window_key: &str, cx: &mut App) -> Entity<Self> {
        PerWindow::of(window_key, cx, |_| Self::default())
    }

    pub fn show(&mut self, upload: Upload, cx: &mut Context<Self>) {
        self.open = Some(upload);
        cx.notify();
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        self.open = None;
        cx.notify();
    }
}

/// Whether the connection takes uploads.
pub fn accepts_upload(connection_id: &str, cx: &App) -> bool {
    let Some(all) = Shared::<Connections>::try_get(cx) else {
        return false;
    };
    let all = all.read(cx);
    all.has_cap(connection_id, "fileTransfer")
        && all.has_cap(connection_id, "canInsert")
        && !all.record(connection_id).is_some_and(|r| r.read_only)
}

/// "Upload file" of a bucket or prefix row; `None` when the connection takes none.
pub fn upload_item(uploads: &Entity<Uploads>, upload: Upload, cx: &App) -> Option<MenuItem> {
    if !accepts_upload(&upload.connection_id, cx) {
        return None;
    }
    let uploads = uploads.clone();
    let label = t(cx, studio::BROWSE_UPLOAD_LABEL, &[]);
    Some(MenuItem::action(
        Entry::new("upload-file", label, "cloud-upload"),
        None,
        false,
        move |cx| {
            let upload = upload.clone();
            uploads.update(cx, |uploads, cx| uploads.show(upload, cx));
        },
    ))
}
