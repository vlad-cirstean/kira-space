//! Which connection dialog of a window is open, and the view that shows it. New connection hands
//! over to the file dialog once the file exists.

use gpui::{
    AnyElement, App, AppContext as _, Context, Empty, Entity, IntoElement, Render, SharedString,
    Subscription, Window,
};
use kira_core::text::t;
use kira_core::view::layers::{HostLayers, LayerSlot};
use kira_i18n::messages::catalog::common;
use kira_query::hub;
use kira_ui::overlay::{Dialog, dialog};
use kira_wire::channels::{MENU_IMPORT_DATA_GRIP, MENU_NEW_CONNECTION};

use crate::credentials_dialog::CredentialsDialog;
use crate::datagrip::DatagripImport;
use crate::file_dialog::{FileDialog, Section};
use crate::filters_dialog::FiltersDialog;
use crate::new_dialog::NewDialog;
use kira_core::view::dialog_host;
use kira_core::view::overlays::OverlayRegistry;

/// A dialog view that answers Escape only while it is the top layer.
pub(crate) trait Layered: Sized + 'static {
    fn top(&mut self) -> &mut bool;

    fn set_top(&mut self, top: bool, cx: &mut Context<Self>) {
        if std::mem::replace(self.top(), top) != top {
            cx.notify();
        }
    }
}

/// A dialog with the shared close button label.
pub(crate) fn frame(testid: &'static str, title: impl Into<SharedString>, cx: &App) -> Dialog {
    dialog(testid, title, t(cx, common::ACTION_CLOSE_LABEL, &[]))
}

/// [`dialog_host::guarded`] for a dialog whose close needs no window.
pub(crate) fn guarded<V: 'static>(
    view: Dialog,
    close: fn(&mut V, &mut Context<V>),
    cx: &Context<V>,
) -> Dialog {
    dialog_host::guarded(view, move |this, _, cx| close(this, cx), cx)
}

#[derive(Default)]
pub(crate) struct Dialogs {
    new_open: bool,
    /// The connection file open in the file dialog.
    file: Option<String>,
    /// The section the file dialog is asked to show, taken as it is applied.
    section: Option<Section>,
    /// The connection whose credentials are being updated.
    credentials: Option<String>,
    /// The connection whose filters are open, and the row they were opened on.
    filters: Option<(String, String)>,
}

impl Dialogs {
    kira_core::window_default!();

    pub(crate) fn open_new(&mut self, cx: &mut Context<Self>) {
        self.new_open = true;
        cx.notify();
    }

    pub(crate) fn close_new(&mut self, cx: &mut Context<Self>) {
        self.new_open = false;
        cx.notify();
    }

    pub(crate) fn open_file(&mut self, file: &str, cx: &mut Context<Self>) {
        self.file = Some(file.to_owned());
        cx.notify();
    }

    pub(crate) fn open_file_on(&mut self, file: &str, section: Section, cx: &mut Context<Self>) {
        self.section = Some(section);
        self.open_file(file, cx);
    }

    pub(crate) fn open_credentials(&mut self, id: &str, cx: &mut Context<Self>) {
        self.credentials = Some(id.to_owned());
        cx.notify();
    }

    pub(crate) fn close_credentials(&mut self, cx: &mut Context<Self>) {
        self.credentials = None;
        cx.notify();
    }

    pub(crate) fn open_filters(&mut self, id: &str, path: &str, cx: &mut Context<Self>) {
        self.filters = Some((id.to_owned(), path.to_owned()));
        cx.notify();
    }

    pub(crate) fn close_filters(&mut self, cx: &mut Context<Self>) {
        self.filters = None;
        cx.notify();
    }

    pub(crate) fn close_file(&mut self, cx: &mut Context<Self>) {
        self.file = None;
        cx.notify();
    }
}

pub(crate) struct ConnectHost {
    dialogs: Entity<Dialogs>,
    new: Option<Entity<NewDialog>>,
    file: Option<(String, Entity<FileDialog>)>,
    credentials: Option<Entity<CredentialsDialog>>,
    filters: Option<Entity<FiltersDialog>>,
    import: Entity<DatagripImport>,
    new_layer: LayerSlot,
    import_layer: LayerSlot,
    credentials_layer: LayerSlot,
    filters_layer: LayerSlot,
    file_layer: LayerSlot,
    layers: HostLayers,
    _subscriptions: Vec<Subscription>,
}

impl ConnectHost {
    pub(crate) fn new(window_key: &str, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let dialogs = Dialogs::of(window_key, cx);
        let import = DatagripImport::of(window_key, cx);
        let layers = HostLayers::of(window, cx);
        let (key, handle, chosen) = (
            window_key.to_owned(),
            window.window_handle(),
            import.clone(),
        );
        let new_connection = {
            let (key, dialogs) = (window_key.to_owned(), dialogs.clone());
            hub::subscribe(MENU_NEW_CONNECTION, cx, move |push, cx| {
                if push.reaches(&key, handle, cx) {
                    dialogs.update(cx, |dialogs, cx| dialogs.open_new(cx));
                }
            })
        };
        let subscriptions = vec![
            new_connection,
            cx.observe_in(&dialogs, window, Self::sync),
            cx.observe_in(&import, window, |this, import, window, cx| {
                let open = import.read(cx).open();
                this.layers.sync(&mut this.import_layer, open, window, cx);
                cx.notify();
            }),
            hub::subscribe(MENU_IMPORT_DATA_GRIP, cx, move |push, cx| {
                if push.reaches(&key, handle, cx) {
                    chosen.update(cx, |import, cx| import.choose(cx));
                }
            }),
        ];
        Self {
            dialogs,
            new: None,
            file: None,
            credentials: None,
            filters: None,
            import,
            new_layer: LayerSlot::default(),
            import_layer: LayerSlot::default(),
            credentials_layer: LayerSlot::default(),
            file_layer: LayerSlot::default(),
            filters_layer: LayerSlot::default(),
            layers,
            _subscriptions: subscriptions,
        }
    }

    fn sync(&mut self, dialogs: Entity<Dialogs>, window: &mut Window, cx: &mut Context<Self>) {
        let (new_open, file, credentials, filters) = {
            let d = dialogs.read(cx);
            (
                d.new_open,
                d.file.clone(),
                d.credentials.clone(),
                d.filters.clone(),
            )
        };
        match (filters, self.filters.is_some()) {
            (Some((id, path)), false) => {
                let dialogs = self.dialogs.clone();
                self.filters = Some(cx.new(|cx| FiltersDialog::new(dialogs, id, path, window, cx)));
            }
            (None, true) => self.filters = None,
            _ => {}
        }
        match (credentials, self.credentials.is_some()) {
            (Some(id), false) => {
                let dialogs = self.dialogs.clone();
                self.credentials =
                    Some(cx.new(|cx| CredentialsDialog::new(dialogs, id, window, cx)));
            }
            (None, true) => self.credentials = None,
            _ => {}
        }
        match (new_open, self.new.is_some()) {
            (true, false) => {
                let dialogs = self.dialogs.clone();
                self.new = Some(cx.new(|cx| NewDialog::new(dialogs, window, cx)));
            }
            (false, true) => self.new = None,
            _ => {}
        }
        if self.file.as_ref().map(|(name, _)| name) != file.as_ref() {
            let dialogs = self.dialogs.clone();
            let confirm = OverlayRegistry::of(window.window_handle().window_id(), cx)
                .map(|overlays| overlays.confirm);
            self.file = file.map(|name| {
                let view = cx.new(|cx| FileDialog::new(dialogs, confirm, name.clone(), window, cx));
                (name, view)
            });
        }
        if let Some((_, view)) = &self.file
            && let Some(section) = dialogs.update(cx, |d, _| d.section.take())
        {
            view.update(cx, |view, cx| view.show(section, cx));
        }
        self.layers
            .sync(&mut self.new_layer, self.new.is_some(), window, cx);
        self.layers
            .sync(&mut self.file_layer, self.file.is_some(), window, cx);
        let open = self.credentials.is_some();
        self.layers
            .sync(&mut self.credentials_layer, open, window, cx);
        let open = self.filters.is_some();
        self.layers.sync(&mut self.filters_layer, open, window, cx);
        cx.notify();
    }
}

impl Render for ConnectHost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let new_top = self.layers.is_top(&self.new_layer, cx);
        let file_top = self.layers.is_top(&self.file_layer, cx);
        if let Some(view) = &self.new {
            view.update(cx, |v, cx| v.set_top(new_top, cx));
        }
        if let Some((_, view)) = &self.file {
            view.update(cx, |v, cx| v.set_top(file_top, cx));
        }
        if let Some(view) = &self.credentials {
            let top = self.layers.is_top(&self.credentials_layer, cx);
            view.update(cx, |v, cx| v.set_top(top, cx));
        }
        if let Some(view) = &self.filters {
            let top = self.layers.is_top(&self.filters_layer, cx);
            view.update(cx, |v, cx| v.set_top(top, cx));
        }
        let import_open = self.import.read(cx).open();
        let import_top = import_open && self.layers.is_top(&self.import_layer, cx);
        if import_open {
            self.import.update(cx, |v, cx| v.set_top(import_top, cx));
        }
        // The dialog is the root: its absolute scrim would clip to nothing in a wrapping box. So
        // one is drawn, the top layer.
        let open: [Option<(AnyElement, bool)>; 5] = [
            self.credentials.as_ref().map(|v| {
                let top = self.layers.is_top(&self.credentials_layer, cx);
                (v.clone().into_any_element(), top)
            }),
            self.filters.as_ref().map(|v| {
                let top = self.layers.is_top(&self.filters_layer, cx);
                (v.clone().into_any_element(), top)
            }),
            import_open.then(|| (self.import.clone().into_any_element(), import_top)),
            self.file
                .as_ref()
                .map(|(_, v)| (v.clone().into_any_element(), file_top)),
            self.new
                .as_ref()
                .map(|v| (v.clone().into_any_element(), new_top)),
        ];
        let mut fallback = None;
        for (view, top) in open.into_iter().flatten() {
            if top {
                return view;
            }
            fallback.get_or_insert(view);
        }
        fallback.unwrap_or_else(|| Empty.into_any_element())
    }
}
