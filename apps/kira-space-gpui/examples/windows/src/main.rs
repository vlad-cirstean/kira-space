//! The window features the app needs: app menu, context menu, dialog, a second window, a popup,
//! state shared between windows and a global shortcut that opens the popup.
//! Usage: windows [--send-chord]

#[cfg(target_os = "linux")]
mod xtest;

use gpui::{
    Action as _, App, AppContext as _, Bounds, Context, Entity, FocusHandle, Global,
    InteractiveElement, IntoElement, KeyBinding, Menu, MenuItem, ParentElement, Render,
    SharedString, Styled, Window, WindowBounds, WindowHandle, WindowKind, WindowOptions, actions,
    div, px, size,
};
use gpui_component::{
    GlobalState, Root, WindowExt as _,
    button::Button,
    menu::{AppMenuBar, ContextMenuExt},
};
use harness::{
    Tokens,
    hook::{self, Node},
};
use kira_app::shortcut;

actions!(
    windows_spike,
    [Increment, ShowDialog, OpenSecond, OpenPopup, ClosePopup]
);

/// The app's default capture chord (`model.DefaultCaptureHotkey`), and another to replace it with.
const CHORD: &str = "CmdOrCtrl+Shift+K";
const OTHER_CHORD: &str = "CmdOrCtrl+Shift+J";

const POPUP_CONTEXT: &str = "Popup";

struct State {
    count: u32,
    fired: u32,
    shortcut: SharedString,
    popup: Option<WindowHandle<Root>>,
}

struct Shared(Entity<State>);

impl Global for Shared {}

fn state(cx: &App) -> Entity<State> {
    cx.global::<Shared>().0.clone()
}

fn increment(cx: &mut App) {
    state(cx).update(cx, |s, cx| {
        s.count += 1;
        cx.notify();
    });
}

fn show_shortcut(status: String, cx: &mut App) {
    println!("{status}");
    state(cx).update(cx, |s, cx| {
        s.shortcut = status.into();
        cx.notify();
    });
}

fn register_chord(chord: &str, cx: &mut App) {
    let status = match shortcut::register(chord, cx) {
        Ok(()) => format!("shortcut {chord} registered"),
        Err(e) => format!("shortcut {chord} failed: {e:#}"),
    };
    show_shortcut(status, cx);
}

fn unregister_chord(chord: &str, cx: &mut App) {
    let status = match shortcut::unregister(chord, cx) {
        Ok(()) => format!("shortcut {chord} released"),
        Err(e) => format!("shortcut {chord} failed: {e:#}"),
    };
    show_shortcut(status, cx);
}

fn label(cx: &App, id: &'static str, text: String) -> impl IntoElement + use<> {
    let tokens = cx.global::<Tokens>();
    let node = Node {
        text: text.clone().into(),
        color: tokens.color("fg"),
        font_size: px(tokens.px("t-md")),
        ..Default::default()
    };
    hook::mark(div().relative(), id, node).child(text)
}

fn button(
    id: &'static str,
    text: &'static str,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    hook::mark(div().relative(), id, Node::default()).child(
        Button::new(id)
            .label(text)
            .on_click(move |_, window, cx| on_click(window, cx)),
    )
}

/// The background and text every window uses.
fn page(cx: &App) -> gpui::Div {
    let tokens = cx.global::<Tokens>();
    hook::frame(div().size_full().flex().flex_col())
        .p_4()
        .gap_3()
        .bg(tokens.color("bg"))
        .text_color(tokens.color("fg"))
        .text_size(px(tokens.px("t-md")))
}

/// Opens a window holding `build`'s view; `opened` gets its handle once the platform has it.
fn open<V: Render + 'static>(
    cx: &mut App,
    options: WindowOptions,
    build: impl FnOnce(&mut Window, &mut App) -> Entity<V> + 'static,
    opened: impl FnOnce(WindowHandle<Root>, &mut App) + 'static,
) {
    let task = cx.open_window(options, |window, cx| {
        let view = build(window, cx);
        cx.new(|cx| Root::new(view, window, cx))
    });
    cx.spawn(async move |cx| match task.await {
        Ok(handle) => cx.update(|cx| opened(handle, cx)),
        Err(e) => eprintln!("windows: cannot open a window: {e:#}"),
    })
    .detach();
}

fn open_second(cx: &mut App) {
    let bounds = Bounds::centered(None, size(px(420.0), px(260.0)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        ..Default::default()
    };
    open(cx, options, |_, cx| cx.new(Second::new), |_, _| {});
}

/// One popup at a time: a second request raises the open one.
fn open_popup(cx: &mut App) {
    let shared = state(cx);
    if let Some(popup) = shared.read(cx).popup
        && popup
            .update(cx, |_, window, _| window.activate_window())
            .is_ok()
    {
        return;
    }
    let bounds = Bounds::centered(None, size(px(320.0), px(160.0)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: None,
        kind: WindowKind::PopUp,
        is_resizable: false,
        is_minimizable: false,
        ..Default::default()
    };
    open(
        cx,
        options,
        |window, cx| cx.new(|cx| Popup::new(window, cx)),
        move |popup, cx| {
            shared.update(cx, |s, cx| {
                s.popup = Some(popup);
                cx.notify();
            });
        },
    );
}

struct Main {
    focus: FocusHandle,
    menu_bar: Entity<AppMenuBar>,
}

impl Main {
    fn show_dialog(&mut self, _: &ShowDialog, window: &mut Window, cx: &mut Context<Self>) {
        window.open_dialog(cx, |dialog, _, cx| {
            dialog.title("Dialog").child(label(
                cx,
                "dialog-body",
                "Press Escape to close".to_owned(),
            ))
        });
    }
}

impl Render for Main {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shared = state(cx).read(cx);
        let (count, fired, status) = (shared.count, shared.fired, shared.shortcut.to_string());
        let windows = cx.windows().len();
        let focused = self.focus.is_focused(window);
        let tokens = cx.global::<Tokens>();
        let area = hook::mark(div().relative(), "context-area", Node::default())
            .id("context-area")
            .h(px(80.0))
            .border_1()
            .border_color(tokens.color("border"))
            .child(div().p_2().child("Right click here"))
            .context_menu(|menu, _, _| {
                menu.menu_element(Increment.boxed_clone(), |_, cx| {
                    label(cx, "context-increment", "Increment".to_owned())
                })
            });
        page(cx)
            .track_focus(&self.focus)
            .on_action(|_: &Increment, _, cx| increment(cx))
            .on_action(|_: &OpenSecond, _, cx| open_second(cx))
            .on_action(|_: &OpenPopup, _, cx| open_popup(cx))
            .on_action(cx.listener(Self::show_dialog))
            .child(
                hook::mark(div().relative(), "menu-bar", Node::default())
                    .h(px(28.0))
                    .child(self.menu_bar.clone()),
            )
            .child(label(cx, "count", format!("count {count}")))
            .child(label(cx, "windows", format!("windows {windows}")))
            .child(label(cx, "focus", format!("focused {focused}")))
            .child(label(cx, "shortcut", status))
            .child(label(cx, "fired", format!("fired {fired}")))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(button("btn-increment", "Increment", |_, cx| increment(cx)))
                    .child(button("btn-second", "Second window", |_, cx| {
                        open_second(cx)
                    }))
                    .child(button("btn-popup", "Popup", |_, cx| open_popup(cx)))
                    .child(button("btn-dialog", "Dialog", |window, cx| {
                        window.dispatch_action(ShowDialog.boxed_clone(), cx)
                    })),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(button("btn-chord", "Register", |_, cx| {
                        register_chord(CHORD, cx)
                    }))
                    .child(button("btn-chord-other", "Replace", |_, cx| {
                        register_chord(OTHER_CHORD, cx)
                    }))
                    .child(button("btn-chord-release", "Release", |_, cx| {
                        unregister_chord(CHORD, cx)
                    })),
            )
            .child(area)
    }
}

struct Second;

impl Second {
    fn new(cx: &mut Context<Self>) -> Self {
        cx.observe(&state(cx), |_, _, cx| cx.notify()).detach();
        Self
    }
}

impl Render for Second {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let count = state(cx).read(cx).count;
        page(cx)
            .child(label(cx, "count", format!("count {count}")))
            .child(button("btn-increment", "Increment", |_, cx| increment(cx)))
            .child(button("btn-close", "Close", |window, _| {
                window.remove_window()
            }))
    }
}

struct Popup {
    focus: FocusHandle,
}

impl Popup {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&state(cx), |_, _, cx| cx.notify()).detach();
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        Self { focus }
    }
}

impl Render for Popup {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let count = state(cx).read(cx).count;
        page(cx)
            .key_context(POPUP_CONTEXT)
            .track_focus(&self.focus)
            .on_action(|_: &ClosePopup, window, _| window.remove_window())
            .child(label(cx, "popup-body", format!("Popup, count {count}")))
    }
}

fn set_menus(cx: &mut App) {
    let menus = || {
        [
            Menu {
                name: "File".into(),
                items: vec![
                    MenuItem::action("Second window", OpenSecond),
                    MenuItem::action("Dialog", ShowDialog),
                ],
                disabled: false,
            },
            Menu {
                name: "Count".into(),
                items: vec![MenuItem::action("Increment", Increment)],
                disabled: false,
            },
        ]
    };
    // The platform draws these on macOS; on Linux `AppMenuBar` draws them in the window.
    cx.set_menus(menus());
    GlobalState::global_mut(cx).set_app_menus(menus().into_iter().map(Menu::owned).collect());
}

fn build_main(window: &mut Window, cx: &mut App) -> Entity<Main> {
    let shared = cx.new(|_| State {
        count: 0,
        fired: 0,
        shortcut: SharedString::default(),
        popup: None,
    });
    cx.set_global(Shared(shared.clone()));
    cx.bind_keys([KeyBinding::new("escape", ClosePopup, Some(POPUP_CONTEXT))]);
    set_menus(cx);

    shortcut::install(
        |_, cx| {
            state(cx).update(cx, |s, cx| {
                s.fired += 1;
                cx.notify();
            });
            open_popup(cx);
        },
        cx,
    );
    register_chord(CHORD, cx);
    // A test types the chord from another process, which needs the display's name.
    if let Ok(display) = std::env::var("DISPLAY") {
        println!("display: {display}");
    }

    let focus = cx.focus_handle();
    focus.focus(window, cx);
    let menu_bar = AppMenuBar::new(cx);
    cx.new(|cx: &mut Context<Main>| {
        cx.observe(&shared, |_, _, cx| cx.notify()).detach();
        // The window count changes without any state of this view changing.
        let view = cx.entity().downgrade();
        cx.on_window_closed(move |cx, _| {
            view.update(cx, |_, cx| cx.notify()).ok();
        })
        .detach();
        Main { focus, menu_bar }
    })
}

fn main() {
    if std::env::args().any(|a| a == "--send-chord") {
        #[cfg(target_os = "linux")]
        if let Err(e) = xtest::send_chord() {
            eprintln!("windows: {e:#}");
            std::process::exit(1);
        }
        #[cfg(not(target_os = "linux"))]
        {
            eprintln!("windows: --send-chord is X11 only");
            std::process::exit(2);
        }
        #[cfg(target_os = "linux")]
        return;
    }
    harness::run("windows", build_main);
}
