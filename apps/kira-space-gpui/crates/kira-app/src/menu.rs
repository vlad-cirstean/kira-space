//! The application menu, in the order of the Wails app's template. An item with a chord runs the
//! same command as the chord, so the system shows its key from the keymap.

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
use crate::{platform, window};

actions!(
    kira_menu,
    [
        /// The system's About panel.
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
    cx.on_action(|_: &About, cx| platform::about(cx));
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
/// with no active window at all.
fn app_wide(action: &Shortcut, cx: &mut App) {
    let id = action.id;
    let served = matches!(
        id,
        ShortcutId::AppSettings | ShortcutId::AppCheckForUpdates | ShortcutId::WindowNew
    );
    if !served {
        cx.propagate();
        return;
    }
    if cx
        .active_window()
        .is_some_and(|window| Commands::run(window, id, cx))
    {
        return;
    }
    if id == ShortcutId::WindowNew {
        kira_shell::open_window(cx);
        return;
    }
    for key in Registry::keys(cx) {
        if Registry::handle(&key, cx).is_some_and(|window| Commands::run(window, id, cx)) {
            window::raise(&key, cx);
            return;
        }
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
        // No window serves this command yet.
        chord(
            backend::SPACE_MENU_REVIEW_CODE_LABEL,
            ShortcutId::AdeReviewCode,
        )
        .disabled(true),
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
    use std::collections::BTreeMap;
    use std::rc::Rc;

    use gpui::TestAppContext;
    use kira_backend::fake::Fake;
    use kira_core::clock::Clock;
    use kira_core::persisted::{MemoryStorage, Persisted};
    use kira_wire::appstorage::WindowRecord;
    use kira_wire::bridge::WINDOWS_SERVICE_OPEN_NEW;
    use kira_wire::hostcall::{WindowKind, WindowOpenArgs};

    use super::*;

    #[gpui::test]
    fn items_run_with_and_without_a_window(cx: &mut TestAppContext) {
        let fake = Fake::new();
        let pushed = Rc::new(Cell::new(0));
        let seen = pushed.clone();
        cx.update(|cx| {
            gpui_component::init(cx);
            Clock::install_system(cx);
            cx.set_global(Persisted(Rc::new(MemoryStorage::new(BTreeMap::new()))));
            crate::start(fake.clone(), cx);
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

        let args = WindowOpenArgs {
            kind: WindowKind::NORMAL,
            record: WindowRecord {
                key: "main".into(),
                ..WindowRecord::default()
            },
        };
        cx.update(|cx| window::open(&args, cx));
        cx.run_until_parked();
        cx.update(|cx| {
            if let Some(window) = Registry::handle("main", cx) {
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
}
