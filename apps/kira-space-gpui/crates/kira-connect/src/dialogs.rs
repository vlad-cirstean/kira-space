//! Which connection dialog of a window is open, and the view that shows it. New connection hands
//! over to the file dialog once the file exists.

use gpui::{
    AnyElement, App, AppContext as _, Context, Empty, Entity, IntoElement, Render, Subscription,
    Window,
};
use kira_query::hub;
use kira_ui::overlay::Dialog;
use kira_wire::channels::{MENU_IMPORT_DATA_GRIP, MENU_NEW_CONNECTION};

use crate::credentials_dialog::CredentialsDialog;
use crate::datagrip::DatagripImport;
use crate::file_dialog::{FileDialog, Section};
use crate::filters_dialog::FiltersDialog;
use crate::new_dialog::NewDialog;
use kira_core::view::dialog_host::{self, DialogHost, DialogView, follow_host};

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
    new: Entity<DialogHost<NewDialog>>,
    file: Entity<DialogHost<FileDialog>>,
    credentials: Entity<DialogHost<CredentialsDialog>>,
    filters: Entity<DialogHost<FiltersDialog>>,
    import: Entity<DialogHost<DatagripImport>>,
    _subscriptions: Vec<Subscription>,
}

impl ConnectHost {
    pub(crate) fn new(window_key: &str, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let dialogs = Dialogs::of(window_key, cx);
        let chosen = DatagripImport::of(window_key, cx);
        // Each host follows the model in the order made here, which orders layers opened at once.
        let new = follow_host(
            &dialogs,
            |d: &Dialogs| d.new_open.then_some(()),
            |(), dialogs, window, cx| NewDialog::new(dialogs, window, cx),
            window,
            cx,
        );
        let file = follow_host(
            &dialogs,
            |d: &Dialogs| d.file.clone(),
            |name, dialogs, window, cx| FileDialog::new(dialogs, name, window, cx),
            window,
            cx,
        );
        let credentials = follow_host(
            &dialogs,
            |d: &Dialogs| d.credentials.clone(),
            |id, dialogs, window, cx| CredentialsDialog::new(dialogs, id, window, cx),
            window,
            cx,
        );
        let filters = follow_host(
            &dialogs,
            |d: &Dialogs| d.filters.clone(),
            |(id, path), dialogs, window, cx| FiltersDialog::new(dialogs, id, path, window, cx),
            window,
            cx,
        );
        let import = cx.new(|cx| DialogHost::new(window, cx));
        let (key, handle) = (window_key.to_owned(), window.window_handle());
        let new_connection = {
            let (key, dialogs) = (key.clone(), dialogs.clone());
            hub::subscribe(MENU_NEW_CONNECTION, cx, move |push, cx| {
                if push.reaches(&key, handle, cx) {
                    dialogs.update(cx, |dialogs, cx| dialogs.open_new(cx));
                }
            })
        };
        let subscriptions = vec![
            new_connection,
            cx.observe(&new, |_, _, cx| cx.notify()),
            cx.observe(&file, |_, _, cx| cx.notify()),
            cx.observe(&credentials, |_, _, cx| cx.notify()),
            cx.observe(&filters, |_, _, cx| cx.notify()),
            cx.observe(&import, |_, _, cx| cx.notify()),
            cx.observe_in(&dialogs, window, Self::show_section),
            cx.observe_in(&chosen, window, Self::follow_import),
            hub::subscribe(MENU_IMPORT_DATA_GRIP, cx, move |push, cx| {
                if push.reaches(&key, handle, cx) {
                    chosen.update(cx, |import, cx| import.choose(cx));
                }
            }),
        ];
        Self {
            new,
            file,
            credentials,
            filters,
            import,
            _subscriptions: subscriptions,
        }
    }

    /// Hands the file dialog the section it is asked to show.
    fn show_section(&mut self, dialogs: Entity<Dialogs>, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(view) = self.file.read(cx).view().cloned()
            && let Some(section) = dialogs.update(cx, |d, _| d.section.take())
        {
            view.update(cx, |view, cx| view.show(section, cx));
        }
    }

    /// The import model outlives its dialog, so the host takes it up and drops it as it opens.
    fn follow_import(
        &mut self,
        import: Entity<DatagripImport>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let open = import.read(cx).open();
        self.import.update(cx, |host, cx| {
            if open && host.view().is_none() {
                host.show(import, window, cx);
            } else if !open && host.view().is_some() {
                host.close(window, cx);
            }
        });
    }
}

/// A host's dialog, and whether it is the top layer.
fn shown<V: DialogView>(host: &Entity<DialogHost<V>>, cx: &App) -> Option<(AnyElement, bool)> {
    let top = host.read(cx).on_top(cx)?;
    Some((host.clone().into_any_element(), top))
}

impl Render for ConnectHost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The dialog is the root: its absolute scrim would clip to nothing in a wrapping box. So
        // one is drawn, the top layer.
        let open: [Option<(AnyElement, bool)>; 5] = [
            shown(&self.credentials, cx),
            shown(&self.filters, cx),
            shown(&self.import, cx),
            shown(&self.file, cx),
            shown(&self.new, cx),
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
