//! The application menu. An item with a chord runs the same command as the chord, so the system
//! shows its key from the keymap.

use gpui::{Action, App, KeyBinding, Menu, MenuItem, OsAction, SystemMenuType, Window, actions};
use gpui_component::input::{Copy, Cut, Paste, Redo, SelectAll, Undo};
use kira_core::commands::Commands;
use kira_core::shortcuts::{self, Shortcut, ShortcutId};
use kira_core::text::t;
use kira_core::view::PRODUCT;
use kira_core::windows::Windows as Registry;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{backend, common};
use kira_query::hub;
use kira_wire::Channel;
use kira_wire::channels::{
    MENU_IMPORT_DATA_GRIP, MENU_IMPORT_POSTMAN, MENU_NEW_CONNECTION, MENU_NEW_REQUEST,
};

use crate::slices::app_state;
use crate::window;

actions!(
    kira_menu,
    [
        /// Settings on its About page.
        About,
        /// Stops the agents of every host, after asking.
        StopAll,
        HideApp,
        HideOthers,
        ShowAll,
        Minimize,
        Zoom
    ]
);

/// A menu item without a chord: the active window's subscribers of `channel` take it.
#[derive(Clone, PartialEq, Action)]
#[action(namespace = kira_menu, no_json)]
pub(crate) struct MenuPush {
    channel: &'static str,
}

/// Sets the menu bar and serves its items. Once, after `Commands::install` and the windows.
pub(crate) fn install(cx: &mut App) {
    // The keys the system gives these items by default.
    if shortcuts::is_mac(cx) {
        cx.bind_keys([
            KeyBinding::new("cmd-h", HideApp, None),
            KeyBinding::new("alt-cmd-h", HideOthers, None),
            KeyBinding::new("cmd-m", Minimize, None),
        ]);
    }
    cx.on_action(|_: &About, cx| about(cx));
    cx.on_action(|_: &StopAll, cx| app_state::stop_all(cx));
    cx.on_action(|_: &HideApp, cx| cx.hide());
    cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
    cx.on_action(|_: &Minimize, cx| on_active_window(cx, |window| window.minimize_window()));
    cx.on_action(|_: &Zoom, cx| on_active_window(cx, |window| window.zoom_window()));
    cx.on_action(|push: &MenuPush, cx| {
        if cx.active_window().is_some() {
            hub::push_local(Channel::new(push.channel), cx);
        }
    });
    // Registered after `Commands`, so it sees a chord first.
    cx.on_action(app_wide);
    cx.set_menus(menus(cx));
}

fn on_active_window(cx: &mut App, act: fn(&Window)) {
    // The dispatching window is borrowed until the dispatch ends.
    cx.defer(move |cx| {
        if let Some(handle) = cx.active_window() {
            handle.update(cx, |_, window, _| act(window)).ok();
        }
    });
}

/// Settings, the update check and a new window work from a window that does not serve them, and
/// with no active window at all. Close window works on an active window without a frame.
fn app_wide(action: &Shortcut, cx: &mut App) {
    let id = action.id;
    let served = matches!(
        id,
        ShortcutId::AppSettings
            | ShortcutId::AppCheckForUpdates
            | ShortcutId::WindowNew
            | ShortcutId::WindowClose
    );
    if !served {
        cx.propagate();
        return;
    }
    let active = cx.active_window();
    if active.is_some_and(|window| Commands::run(window, id, cx)) {
        return;
    }
    if id == ShortcutId::WindowNew {
        kira_shell::open_window(cx);
        return;
    }
    if id == ShortcutId::WindowClose {
        if let Some(window) = active {
            window::close_unframed(window, cx);
        }
        return;
    }
    run_in_front(id, cx);
}

/// Runs `id` in the frontmost window that serves it, else the first by key, and raises it.
fn run_in_front(id: ShortcutId, cx: &mut App) -> Option<String> {
    let stack = cx.window_stack().unwrap_or_default();
    let front = stack
        .iter()
        .filter_map(|window| Registry::key_of(window.window_id(), cx));
    let keys: Vec<String> = front.chain(Registry::keys(cx)).collect();
    for key in keys {
        if Registry::handle(&key, cx).is_some_and(|window| Commands::run(window, id, cx)) {
            window::raise(&key, cx);
            return Some(key);
        }
    }
    None
}

/// Opens Settings as its chord does, then turns it to About.
fn about(cx: &mut App) {
    let id = ShortcutId::AppSettings;
    let active = cx.active_window();
    let key = match active {
        Some(window) if Commands::run(window, id, cx) => Registry::key_of(window.window_id(), cx),
        _ => run_in_front(id, cx),
    };
    if let Some(key) = key {
        kira_shell::settings_dialog(&key, cx).update(cx, |model, cx| model.open_at("About", cx));
    }
}

fn menus(cx: &App) -> [Menu; 4] {
    let say = |message: Message| t(cx, message, &[]);
    let named = |message: Message| t(cx, message, &[("appName", PRODUCT.into())]);
    let chord = |message: Message, id: ShortcutId| MenuItem::action(say(message), Shortcut { id });
    let push = |message: Message, channel: Channel<()>| {
        let channel = channel.name();
        MenuItem::action(say(message), MenuPush { channel })
    };
    let line = MenuItem::separator;

    let app = Menu::new(PRODUCT).items([
        MenuItem::action(named(backend::MENU_ABOUT_LABEL), About),
        chord(
            backend::MENU_CHECK_FOR_UPDATES_LABEL,
            ShortcutId::AppCheckForUpdates,
        ),
        line(),
        chord(backend::MENU_SETTINGS_LABEL, ShortcutId::AppSettings),
        line(),
        chord(backend::MENU_NEW_LABEL, ShortcutId::AppNew),
        chord(
            backend::MENU_NEW_ALTERNATE_LABEL,
            ShortcutId::AppNewAlternate,
        ),
        push(backend::MENU_NEW_CONNECTION_LABEL, MENU_NEW_CONNECTION),
        push(backend::MENU_NEW_REQUEST_LABEL, MENU_NEW_REQUEST),
        line(),
        chord(backend::MENU_IMPORT_LABEL, ShortcutId::AppImport),
        push(backend::MENU_IMPORT_POSTMAN_LABEL, MENU_IMPORT_POSTMAN),
        push(backend::MENU_IMPORT_DATA_GRIP_LABEL, MENU_IMPORT_DATA_GRIP),
        line(),
        MenuItem::action(say(backend::MENU_STOP_ALL_LABEL), StopAll),
        line(),
        MenuItem::os_submenu(say(backend::MENU_SERVICES_LABEL), SystemMenuType::Services),
        line(),
        MenuItem::action(named(backend::MENU_HIDE_LABEL), HideApp),
        MenuItem::action(say(backend::MENU_HIDE_OTHERS_LABEL), HideOthers),
        MenuItem::action(say(backend::MENU_SHOW_ALL_LABEL), ShowAll),
        line(),
        MenuItem::action(named(backend::MENU_QUIT_LABEL), window::Quit),
    ]);

    let edit = |message: Message, action: Box<dyn Action>, os_action| MenuItem::Action {
        name: say(message).into(),
        action,
        os_action: Some(os_action),
        checked: false,
        disabled: false,
    };
    let edit = Menu::new(say(backend::MENU_EDIT_LABEL)).items([
        edit(backend::MENU_UNDO_LABEL, Box::new(Undo), OsAction::Undo),
        edit(backend::MENU_REDO_LABEL, Box::new(Redo), OsAction::Redo),
        line(),
        edit(backend::MENU_CUT_LABEL, Box::new(Cut), OsAction::Cut),
        edit(common::ACTION_COPY_LABEL, Box::new(Copy), OsAction::Copy),
        edit(common::ACTION_PASTE_LABEL, Box::new(Paste), OsAction::Paste),
        edit(
            backend::MENU_SELECT_ALL_LABEL,
            Box::new(SelectAll),
            OsAction::SelectAll,
        ),
    ]);

    let view = Menu::new(say(backend::MENU_VIEW_LABEL)).items([
        chord(
            backend::MENU_TOGGLE_PROJECT_PANEL_LABEL,
            ShortcutId::ViewToggleProjectPanel,
        ),
        chord(
            backend::MENU_TOGGLE_OPERATIONS_PANEL_LABEL,
            ShortcutId::ViewToggleOperationsPanel,
        ),
        line(),
        chord(
            backend::MENU_COMMAND_PALETTE_LABEL,
            ShortcutId::ViewCommandPalette,
        ),
        chord(backend::MENU_FIND_LABEL, ShortcutId::ViewFind),
        chord(
            backend::MENU_ENVIRONMENTS_LABEL,
            ShortcutId::AppEnvironments,
        ),
        chord(
            backend::SPACE_MENU_REVIEW_CODE_LABEL,
            ShortcutId::AdeReviewCode,
        ),
        chord(
            backend::MENU_TOGGLE_TASK_DETAILS_LABEL,
            ShortcutId::AdeToggleTaskPanel,
        ),
        chord(backend::MENU_REFRESH_LABEL, ShortcutId::ViewRefresh),
        chord(backend::MENU_RUN_STATEMENT_LABEL, ShortcutId::ViewRun),
        chord(backend::MENU_RUN_ALL_LABEL, ShortcutId::ViewRunAll),
        chord(backend::MENU_FORMAT_LABEL, ShortcutId::ViewFormat),
    ]);

    let windows = Menu::new(say(backend::MENU_WINDOW_LABEL)).items([
        chord(backend::MENU_NEXT_TAB_LABEL, ShortcutId::TabNext),
        chord(backend::MENU_PREVIOUS_TAB_LABEL, ShortcutId::TabPrev),
        chord(backend::MENU_CLOSE_TAB_LABEL, ShortcutId::TabClose),
        line(),
        chord(backend::MENU_NEW_WINDOW_LABEL, ShortcutId::WindowNew),
        line(),
        MenuItem::action(say(backend::MENU_MINIMIZE_LABEL), Minimize),
        MenuItem::action(say(backend::MENU_ZOOM_LABEL), Zoom),
        chord(backend::MENU_CLOSE_WINDOW_LABEL, ShortcutId::WindowClose),
    ]);

    [app, edit, view, windows]
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use std::cell::RefCell;
    use std::sync::Arc;

    use gpui::TestAppContext;
    use kira_backend::fake::Fake;
    use kira_core::clock::Clock;
    use kira_core::shortcuts::{SHORTCUTS, Scope};
    use kira_core::tabs::kinds::LOCAL_FILE;
    use kira_core::view::overlays::OverlayRegistry;
    use kira_wire::bridge::{
        self, OpenedFilesReadArgs, OpenedFilesWindowArgs, TabsListArgs, WINDOWS_SERVICE_OPEN_NEW,
    };
    use kira_wire::codeworkspace::FileContent;
    use kira_wire::hostcall::WindowEvent;
    use kira_wire::model::{ConnectionState, ConnectionSummary, Settings, TabRecord};
    use kira_wire::windowsvc::{EnsureArgs, EnsureResult};
    use serde_json::Value;

    use super::*;
    use crate::window::tests::{KEY, open_key, open_main, start, start_over};

    /// The expected layout: labels as catalog keys, channels and system roles.
    const TEMPLATE: &str = include_str!("../testdata/menu.json");
    const CATALOG: &str = include_str!("../../../../../packages/theme/src/i18n/en.json");

    /// One item as the expected layout names it: a separator, a system role, or a label with its
    /// channel where the item pushes one.
    fn built(item: &MenuItem) -> String {
        let (name, action, os_action) = match item {
            MenuItem::Separator => return "-".into(),
            MenuItem::SystemMenu(_) => return "role:services".into(),
            MenuItem::Submenu(menu) => return format!("submenu:{}", menu.name),
            MenuItem::Action {
                name,
                action,
                os_action,
                ..
            } => (name, action, os_action),
        };
        let action = action.as_any();
        let role = match os_action {
            Some(OsAction::Undo) => Some("undo"),
            Some(OsAction::Redo) => Some("redo"),
            Some(OsAction::Cut) => Some("cut"),
            Some(OsAction::Copy) => Some("copy"),
            Some(OsAction::Paste) => Some("paste"),
            Some(OsAction::SelectAll) => Some("selectAll"),
            None if action.is::<About>() => Some("about"),
            None if action.is::<HideApp>() => Some("hide"),
            None if action.is::<HideOthers>() => Some("hideOthers"),
            None if action.is::<ShowAll>() => Some("showAll"),
            None if action.is::<Minimize>() => Some("minimise"),
            None if action.is::<Zoom>() => Some("zoom"),
            None => action
                .downcast_ref::<Shortcut>()
                .filter(|chord| chord.id == ShortcutId::WindowClose)
                .map(|_| "closeWindow"),
        };
        match (role, action.downcast_ref::<MenuPush>()) {
            (Some(role), _) => format!("role:{role}"),
            (None, Some(push)) => format!("{name} {}", push.channel),
            (None, None) => name.to_string(),
        }
    }

    /// `entry` of the layout, in the same terms; `pushed` are the channels items push.
    fn listed(entry: &Value, catalog: &Value, pushed: &[&str]) -> String {
        if entry["separator"] == true {
            return "-".into();
        }
        if let Some(role) = entry["role"].as_str() {
            return format!("role:{role}");
        }
        let text = text(&entry["label"], catalog);
        match entry["channel"].as_str() {
            Some(channel) if pushed.contains(&channel) => format!("{text} {channel}"),
            _ => text,
        }
    }

    /// The English text of a catalog key; the unnamed first menu takes the app's name.
    fn text(key: &Value, catalog: &Value) -> String {
        let key = key.as_str().unwrap_or_default();
        if key.is_empty() {
            return PRODUCT.into();
        }
        let pointer = format!("/{}", key.replace('.', "/"));
        let text = catalog.pointer(&pointer).and_then(Value::as_str);
        text.unwrap_or(key).replace("{appName}", PRODUCT)
    }

    #[gpui::test]
    fn the_menu_matches_the_expected_layout(cx: &mut TestAppContext) {
        let template: Value = serde_json::from_str(TEMPLATE).expect("menu.json reads");
        let catalog: Value = serde_json::from_str(CATALOG).expect("en.json reads");
        let pushed = [
            MENU_NEW_CONNECTION.name(),
            MENU_NEW_REQUEST.name(),
            MENU_IMPORT_POSTMAN.name(),
            MENU_IMPORT_DATA_GRIP.name(),
        ];
        let expected: Vec<(String, Vec<String>)> = template
            .as_array()
            .into_iter()
            .flatten()
            .map(|menu| {
                let items = menu["items"].as_array().into_iter().flatten();
                let items = items.map(|entry| listed(entry, &catalog, &pushed));
                (text(&menu["label"], &catalog), items.collect())
            })
            .collect();
        let got: Vec<(String, Vec<String>)> = cx.update(|cx| {
            gpui_component::init(cx);
            Clock::install_system(cx);
            menus(cx)
                .iter()
                .map(|menu| {
                    (
                        menu.name.to_string(),
                        menu.items.iter().map(built).collect(),
                    )
                })
                .collect()
        });
        assert_eq!(got, expected);
        // Proofs open from their task, never from the menu.
        for (_, items) in &got {
            for item in items {
                let item = item.to_lowercase();
                assert!(!item.contains("validation proof"), "{item}");
            }
        }
    }

    /// The menu bar is where a window-wide chord shows: every global binding, and the view
    /// commands a user runs from anywhere in a view, has one item.
    #[gpui::test]
    fn the_menu_shows_every_global_chord_once(cx: &mut TestAppContext) {
        let view = [
            ShortcutId::ViewFind,
            ShortcutId::ViewRefresh,
            ShortcutId::ViewRun,
            ShortcutId::ViewRunAll,
            ShortcutId::ViewFormat,
        ];
        let wanted: Vec<ShortcutId> = SHORTCUTS
            .iter()
            .filter(|binding| binding.scope == Scope::Global)
            .map(|binding| binding.id)
            .chain(view)
            .collect();
        let shown = cx.update(|cx| {
            gpui_component::init(cx);
            Clock::install_system(cx);
            chords(cx)
        });
        for id in &wanted {
            let count = shown.iter().filter(|shown| *shown == id).count();
            assert_eq!(count, 1, "{id:?}");
        }
        assert_eq!(shown.len(), wanted.len());
    }

    /// The chords of every menu item, in menu order.
    fn chords(cx: &App) -> Vec<ShortcutId> {
        menus(cx)
            .iter()
            .flat_map(|menu| &menu.items)
            .filter_map(|item| match item {
                MenuItem::Action { action, .. } => action.as_any().downcast_ref::<Shortcut>(),
                _ => None,
            })
            .map(|chord| chord.id)
            .collect()
    }

    #[gpui::test]
    fn items_run_with_and_without_a_window(cx: &mut TestAppContext) {
        let fake = start(cx);
        let pushed = Rc::new(Cell::new(0));
        let seen = pushed.clone();
        cx.update(|cx| {
            hub::subscribe(MENU_NEW_CONNECTION, cx, move |_, _| {
                seen.set(seen.get() + 1)
            })
            .detach();
        });
        let new_windows = || {
            let calls = fake.calls();
            let name = WINDOWS_SERVICE_OPEN_NEW.name();
            calls.iter().filter(|call| call.method == name).count()
        };
        let push = MenuPush {
            channel: MENU_NEW_CONNECTION.name(),
        };
        let new_window = Shortcut {
            id: ShortcutId::WindowNew,
        };

        cx.update(|cx| {
            cx.dispatch_action(&push);
            cx.dispatch_action(&new_window);
        });
        cx.run_until_parked();
        assert_eq!((pushed.get(), new_windows()), (0, 1));

        open_main(cx);
        cx.update(|cx| {
            if let Some(window) = Registry::handle(KEY, cx) {
                window
                    .update(cx, |_, window, _| window.activate_window())
                    .ok();
            }
        });
        cx.run_until_parked();
        cx.update(|cx| cx.dispatch_action(&push));
        cx.run_until_parked();
        assert_eq!(pushed.get(), 1);
    }

    /// An app whose windows boot into their frame; a `proof-` key skips the role lookups.
    fn start_framed(keys: &[&str], cx: &mut TestAppContext) -> Arc<Fake> {
        let fake = Fake::new();
        fake.on(bridge::SETTINGS_SERVICE_GET_ALL, |_: [(); 0]| {
            Ok(Settings::default())
        });
        fake.on(bridge::CONNECTIONS_SERVICE_LIST, |_: [(); 0]| {
            Ok(Vec::<ConnectionSummary>::new())
        });
        fake.on(bridge::CONNECTIONS_SERVICE_STATES, |_: [(); 0]| {
            Ok(Vec::<ConnectionState>::new())
        });
        fake.on(bridge::CONNECTIONS_SERVICE_SECRETS_STATUS, |_: [(); 0]| {
            Ok(Default::default())
        });
        fake.on(bridge::WINDOWS_SERVICE_ENSURE, |_: (EnsureArgs,)| {
            Ok(EnsureResult {
                mode: "studio".to_owned(),
            })
        });
        fake.on(bridge::TABS_SERVICE_LIST, |_: (TabsListArgs,)| {
            Ok(Vec::<TabRecord>::new())
        });
        start_over(&fake, cx);
        for key in keys {
            open_key(key, cx);
        }
        fake
    }

    fn activate(key: &str, cx: &mut TestAppContext) {
        cx.update(|cx| {
            let handle = Registry::handle(key, cx).expect("the window is open");
            handle
                .update(cx, |_, window, _| window.activate_window())
                .expect("the window is open");
        });
        cx.run_until_parked();
    }

    /// The dialogs open in the window of `key`.
    fn layers(key: &str, cx: &mut TestAppContext) -> usize {
        cx.update(|cx| {
            let handle = Registry::handle(key, cx).expect("the window is open");
            let overlays = OverlayRegistry::of(handle.window_id(), cx).expect("it has layers");
            overlays.layers.read(cx).len()
        })
    }

    #[gpui::test]
    fn menu_items_reach_the_active_window_of_two(cx: &mut TestAppContext) {
        let keys = ["proof-1", "proof-2"];
        start_framed(&keys, cx);
        let chords = cx.update(|cx| chords(cx));
        let ran: Rc<RefCell<Vec<(&str, ShortcutId)>>> = Rc::default();
        let _held: Vec<_> = keys
            .iter()
            .flat_map(|key| chords.iter().map(move |id| (*key, *id)))
            .map(|(key, id)| {
                let ran = ran.clone();
                cx.update(|cx| {
                    let handle = Registry::handle(key, cx).expect("the window is open");
                    handle
                        .update(cx, |_, window, cx| {
                            let run =
                                move |_: &mut Window, _: &mut App| ran.borrow_mut().push((key, id));
                            Commands::register(window, id, run, cx)
                        })
                        .expect("the window is open")
                })
            })
            .collect();
        activate("proof-2", cx);
        for id in &chords {
            cx.update(|cx| cx.dispatch_action(&Shortcut { id: *id }));
            cx.run_until_parked();
        }
        let expected: Vec<_> = chords.iter().map(|id| ("proof-2", *id)).collect();
        assert_eq!(*ran.borrow(), expected);

        assert_eq!(layers("proof-2", cx), 0);
        cx.update(|cx| {
            cx.dispatch_action(&MenuPush {
                channel: MENU_NEW_CONNECTION.name(),
            });
        });
        cx.run_until_parked();
        assert_eq!((layers("proof-1", cx), layers("proof-2", cx)), (0, 1));
    }

    #[gpui::test]
    fn the_find_item_opens_the_find_bar_of_a_file(cx: &mut TestAppContext) {
        let fake = start_framed(&[], cx);
        fake.on(bridge::TABS_SERVICE_LIST, |_: (TabsListArgs,)| {
            Ok(vec![TabRecord {
                id: "file-1".into(),
                path: "/tmp/notes.txt".into(),
                kind: LOCAL_FILE.into(),
                state: serde_json::json!({}),
                active: true,
                ..TabRecord::default()
            }])
        });
        fake.on(
            bridge::OPENED_FILES_SERVICE_IS_FILES_WINDOW,
            |_: (OpenedFilesWindowArgs,)| Ok(true),
        );
        fake.on(
            bridge::OPENED_FILES_SERVICE_READ,
            |_: (OpenedFilesReadArgs,)| {
                Ok(FileContent {
                    kind: "found".into(),
                    text: "one two".into(),
                    ..FileContent::default()
                })
            },
        );
        open_key("files-1", cx);
        activate("files-1", cx);
        let focused = |cx: &mut TestAppContext| {
            cx.update(|cx| {
                let handle = Registry::handle("files-1", cx).expect("the window is open");
                handle
                    .update(cx, |_, window, cx| window.focused(cx))
                    .expect("the window is open")
            })
        };
        let before = focused(cx);
        cx.update(|cx| {
            cx.dispatch_action(&Shortcut {
                id: ShortcutId::ViewFind,
            })
        });
        cx.run_until_parked();
        let after = focused(cx);
        assert!(
            after.is_some() && after != before,
            "the find bar took focus"
        );
    }

    #[gpui::test]
    fn about_opens_settings_on_its_page(cx: &mut TestAppContext) {
        // A window without a frame mounts no dialog, so the deep link stays to be read.
        let fake = start(cx);
        fake.answer_later();
        open_main(cx);
        let model = cx.update(|cx| kira_shell::settings_dialog(KEY, cx));
        // Stands for the title bar, which serves the settings chord.
        let _held = cx.update(|cx| {
            let handle = Registry::handle(KEY, cx).expect("the window is open");
            let model = model.clone();
            handle
                .update(cx, |_, window, cx| {
                    let open = move |_: &mut Window, cx: &mut App| {
                        model.update(cx, |model, cx| model.open(cx));
                    };
                    Commands::register(window, ShortcutId::AppSettings, open, cx)
                })
                .expect("the window is open")
        });
        activate(KEY, cx);
        cx.update(|cx| cx.dispatch_action(&About));
        cx.run_until_parked();
        assert!(model.read_with(cx, |model, _| model.is_open()));
        assert_eq!(
            model.update(cx, |model, _| model.take_section()),
            Some("About")
        );
    }

    #[gpui::test]
    fn close_window_closes_one_without_a_frame(cx: &mut TestAppContext) {
        let fake = start(cx);
        fake.answer_later();
        open_main(cx);
        activate(KEY, cx);
        let close = Shortcut {
            id: ShortcutId::WindowClose,
        };
        cx.update(|cx| cx.dispatch_action(&close));
        cx.run_until_parked();
        let reports = fake.windows();
        assert!(reports.iter().any(|r| r.event == WindowEvent::CLOSING));
        assert!(cx.update(|cx| Registry::keys(cx)).is_empty());
    }
}
