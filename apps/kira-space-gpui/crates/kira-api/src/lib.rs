//! HTTP and gRPC requests, their collections and environments.

pub mod curl;
mod environments;
mod grpc;
mod http;
mod menu;
mod ops;
mod panel;
mod raw_text;
mod report;
mod request;
mod row;
mod start;
mod tabs;

use std::rc::Rc;

use gpui::{AnyView, App, AppContext as _, Context, Entity, Window};
use kira_core::commands::Registration;
use kira_core::dialogs::context_menu::{Entry, MenuItem};
use kira_core::per_window::PerWindow;
use kira_core::shortcuts::ShortcutId;
use kira_core::slices::{ModuleDef, PreparedOpener, Slice, SliceWindow, StatusItem, StatusSide};
use kira_core::tabs::TabKind;
use kira_core::tabs::store::TabsStore;
use kira_core::text::t;
use kira_core::view::palette::PaletteCommand;
use kira_core::windows::WindowRole;
use kira_i18n::messages::catalog::{shared, studio};
use kira_wire::model::TabRecord;
use kira_wire::prepared;

use crate::panel::CollectionsPanel;

#[derive(Default)]
struct Host(Option<Entity<CollectionsPanel>>);

/// The window's one panel: the side bar draws it and the start view acts through it.
fn panel_of(win: &SliceWindow, window: &mut Window, cx: &mut App) -> Entity<CollectionsPanel> {
    let host = PerWindow::<Host>::of(&win.key, cx, |_| Host::default());
    if let Some(panel) = &host.read(cx).0 {
        return panel.clone();
    }
    let panel = cx.new(|cx| CollectionsPanel::new(win, window, cx));
    host.update(cx, |host, _| host.0 = Some(panel.clone()));
    panel
}

/// A failed save shows on the collections strip, a later good one clears it.
pub(crate) fn save_error(win_key: &str, error: Option<String>, cx: &mut App) {
    let host = PerWindow::<Host>::of(win_key, cx, |_| Host::default());
    if let Some(panel) = host.read(cx).0.clone() {
        panel.update(cx, |panel, cx| {
            panel.set_error(error);
            cx.notify();
        });
    }
}

fn new_tab_items(store: &Entity<TabsStore>, cx: &mut App) -> Vec<MenuItem> {
    let item = |id, message, icon, shortcut, kind| {
        let store = store.clone();
        let entry = Entry::new(id, t(cx, message, &[]), icon);
        MenuItem::action(entry, Some(shortcut), false, move |cx| {
            tabs::open(&store, kind, kira_wire::Json::Null, cx);
        })
    };
    vec![
        item(
            "new-request",
            studio::API_COMMON_NEW_REQUEST_LABEL,
            "add",
            ShortcutId::AppNew,
            tabs::HTTP,
        ),
        item(
            "new-grpc-request",
            shared::GRPC_NEW_REQUEST_TITLE,
            "symbol-interface",
            ShortcutId::AppNewAlternate,
            tabs::GRPC,
        ),
    ]
}

pub struct ApiSlice;

impl Slice for ApiSlice {
    fn name(&self) -> &'static str {
        "api"
    }

    fn prepared_openers(&self) -> Vec<(prepared::Kind, PreparedOpener)> {
        vec![(prepared::Kind::CURL, Rc::new(http::open_prepared_curl))]
    }

    fn tab_kinds(&self) -> Vec<Rc<dyn TabKind>> {
        vec![
            Rc::new(environments::EnvironmentsKind),
            Rc::new(http::HTTP_KIND),
            Rc::new(grpc::GRPC_KIND),
        ]
    }

    fn register_commands(
        &self,
        win: &SliceWindow,
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<Registration> {
        vec![environments::register(win, window, cx)]
    }

    fn tab_view(
        &self,
        tab: &TabRecord,
        win: &SliceWindow,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyView> {
        if tab.kind == tabs::HTTP {
            let id = tab.id.clone();
            return Some(
                cx.new(|cx| http::HttpView::new(&id, win, window, cx))
                    .into(),
            );
        }
        if tab.kind == tabs::GRPC {
            let id = tab.id.clone();
            return Some(
                cx.new(|cx| grpc::GrpcView::new(&id, win, window, cx))
                    .into(),
            );
        }
        (tab.kind == environments::KIND).then(|| environments::tab_view(win, window, cx).into())
    }

    fn status_items(&self) -> Vec<StatusItem> {
        vec![StatusItem {
            side: StatusSide::Left,
            order: 10,
            view: Rc::new(|win, window, cx| {
                cx.new(|cx| environments::StatusView::new(win, window, cx))
                    .into()
            }),
        }]
    }

    /// API mode only: each command's sole other path is a menu or the start page.
    fn palette_commands(&self, win: &SliceWindow, cx: &mut App) -> Vec<PaletteCommand> {
        if win.role(cx) != WindowRole::Main || win.stores.mode.read(cx).active() != "api" {
            return Vec::new();
        }
        let host = PerWindow::<Host>::of(&win.key, cx, |_| Host::default());
        let Some(panel) = host.read(cx).0.clone() else {
            return Vec::new();
        };
        let command =
            |id: &'static str,
             message,
             run: fn(&mut CollectionsPanel, &mut Context<CollectionsPanel>)| {
                let panel = panel.clone();
                PaletteCommand {
                    id: id.into(),
                    label: t(cx, message, &[]).into(),
                    run: Rc::new(move |cx: &mut App| panel.update(cx, run)),
                    moves_focus: true,
                }
            };
        vec![
            command(
                "api.dynamicValues",
                studio::API_DYNAMIC_VALUES_TITLE,
                |p, cx| p.dynamic_values(cx),
            ),
            command(
                "api.importCurl",
                studio::API_COMMON_IMPORT_CURL_LABEL,
                |p, cx| p.import_curl(cx),
            ),
        ]
    }

    fn modules(&self) -> Vec<ModuleDef> {
        let mut module = ModuleDef::new("api", studio::MODE_API_LABEL, "globe");
        module.panel = Some(Rc::new(
            |win: &SliceWindow, window: &mut Window, cx: &mut App| -> AnyView {
                panel_of(win, window, cx).into()
            },
        ));
        module.start = Some(Rc::new(
            |win: &SliceWindow, window: &mut Window, cx: &mut App| -> AnyView {
                let panel = panel_of(win, window, cx);
                cx.new(|_| start::ApiStart::new(win, panel)).into()
            },
        ));
        module.new_tab = Some(Rc::new(new_tab_items));
        vec![module]
    }

    /// Made with the window, so the module's chords hold with the side bar closed.
    fn window_hosts(&self, win: &SliceWindow, window: &mut Window, cx: &mut App) -> Vec<AnyView> {
        panel_of(win, window, cx);
        vec![
            environments::dialog_host(win, window, cx).into(),
            http::host_of(&win.key, window, cx).into(),
        ]
    }
}

/// The code body a content type asks for. `wide` also takes `+json`, `+xml` and
/// `text/javascript`.
pub(crate) fn code_language(content_type: &str, wide: bool) -> Option<&'static str> {
    let kind = content_type.split(';').next().unwrap_or_default();
    Some(match kind.trim().to_ascii_lowercase().as_str() {
        "application/json" => "json",
        "application/xml" | "text/xml" => "xml",
        "text/html" => "html",
        "application/javascript" => "javascript",
        "text/javascript" if wide => "javascript",
        other if wide && other.ends_with("+json") => "json",
        other if wide && other.ends_with("+xml") => "xml",
        _ => return None,
    })
}
