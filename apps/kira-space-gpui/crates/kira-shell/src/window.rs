//! The window's title bar: the app's name, the module switcher, the panel toggles, Settings and
//! the window actions.

use std::sync::Arc;

use gpui::{
    App, AppContext as _, Context, Div, Entity, FontWeight, Image, ImageFormat,
    InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Render, ScrollHandle,
    SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, img, px,
};
use kira_core::actions::{Actions, ShowProjectPanel};
use kira_core::commands::{Commands, Registration};
use kira_core::layout::LayoutStore;
use kira_core::log;
use kira_core::mode::ModeStore;
use kira_core::shortcuts::{ShortcutId, chord};
use kira_core::slices::SliceWindow;
use kira_core::stores::Shared;
use kira_core::text::t;
use kira_core::view::window_drag::window_drag;
use kira_core::windows::WindowRole;
use kira_core::work::keep_awake::KeepAwake;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, space, studio, workbench};
use kira_query::client;
use kira_ui::controls::{ActionButton, ButtonSize, ButtonVariant, action_button};
use kira_ui::icon::icon;
use kira_ui::mark::{mark, text};
use kira_ui::overlay::tooltip_card;
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::tokens::{colours, lengths};
use kira_wire::bridge::WINDOWS_SERVICE_OPEN_NEW;

use crate::host_indicator::HostIndicator;
use crate::settings_dialog;

/// The app icon the web title bar shows.
const APP_ICON: &[u8] =
    include_bytes!("../../../../kira-space/build/appicon-xmas.icon/Assets/kira_icon_vector.svg");
/// The web's `size-4` with a 22.37% corner.
const APP_ICON_SIZE: f32 = 16.0;

/// The modules in switcher order, each with its name and codicon.
const MODES: [(&str, Message, &str); 6] = [
    ("ade", common::MODULE_AGENTS_LABEL, "robot"),
    ("automations", common::MODULE_AUTOMATIONS_LABEL, "run-all"),
    ("studio", studio::MODE_STUDIO_LABEL, "database"),
    ("api", studio::MODE_API_LABEL, "globe"),
    ("docker", common::PRODUCT_DOCKER_LABEL, "vm"),
    ("git", common::MODULE_GIT_LABEL, "source-control"),
];

/// The modules whose side panel lists connections, not repositories.
const CONNECTION_MODES: [&str; 3] = ["studio", "api", "docker"];

pub(crate) struct TitleBar {
    key: String,
    mode: Entity<ModeStore>,
    layout: Entity<LayoutStore>,
    awake_watch: Option<Subscription>,
    /// The bar is held; the next move drags the window.
    title_scroll: ScrollHandle,
    icon: Arc<Image>,
    hosts: Entity<HostIndicator>,
    win: SliceWindow,
    _subscriptions: Vec<Subscription>,
    _commands: [Registration; 3],
}

fn open_settings(key: &str, cx: &mut App) {
    settings_dialog(key, cx).update(cx, |model, cx| model.open(cx));
}

/// Asks the backend for one more window.
pub fn open_window(cx: &mut App) {
    let call = client::call(WINDOWS_SERVICE_OPEN_NEW, [], cx);
    log::fire(call, "windows", "cannot open a window", cx);
}

impl TitleBar {
    pub(crate) fn new(win: &SliceWindow, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (mode, layout) = (win.stores.mode.clone(), win.stores.layout.clone());
        let subscriptions = vec![
            cx.observe(&mode, |_, _, cx| cx.notify()),
            cx.observe(&layout, |_, _, cx| cx.notify()),
            cx.observe_global::<Shared<KeepAwake>>(|this, cx| this.watch_awake(cx)),
        ];
        let key = win.key.clone();
        let commands = [
            Commands::register(
                window,
                ShortcutId::AppSettings,
                move |_, cx| open_settings(&key, cx),
                cx,
            ),
            Commands::register(window, ShortcutId::WindowNew, |_, cx| open_window(cx), cx),
            {
                let layout = layout.clone();
                Actions::serve::<ShowProjectPanel>(
                    window,
                    move |_, _, cx| layout.update(cx, |s, cx| s.show_project_panel(cx)),
                    cx,
                )
            },
        ];
        let mut bar = Self {
            win: win.clone(),
            key: win.key.clone(),
            mode,
            layout,
            awake_watch: None,
            title_scroll: ScrollHandle::new(),
            icon: Arc::new(Image::from_bytes(ImageFormat::Svg, APP_ICON.to_vec())),
            hosts: cx.new(|cx| HostIndicator::new(win.key.clone(), cx)),
            _subscriptions: subscriptions,
            _commands: commands,
        };
        bar.watch_awake(cx);
        bar
    }

    fn watch_awake(&mut self, cx: &mut Context<Self>) {
        self.awake_watch = Shared::<KeepAwake>::try_get(cx)
            .map(|store| cx.observe(&store, |_, _, cx| cx.notify()));
        cx.notify();
    }

    fn switcher(&self, cx: &App) -> impl IntoElement {
        let active = self.mode.read(cx).active().to_owned();
        let tabs = MODES.map(|(id, label, glyph)| {
            let (store, label) = (self.mode.clone(), SharedString::from(t(cx, label, &[])));
            div().id(id).child(
                action_button("mode-tab")
                    .name(label.clone())
                    .variant(ButtonVariant::Title)
                    .size(ButtonSize::TitleTab)
                    .content(mark("mode-tab-icon", title_glyph(glyph)))
                    .focus_key(format!("mode-tab-{id}"))
                    .data("mode", id)
                    .pressed(active == id)
                    .tooltip(tooltip_card(label))
                    .on_press(move |_, cx| store.update(cx, |s, cx| s.set_mode(id, cx))),
            )
        });
        mark(
            "mode-switcher",
            div()
                .flex()
                .items_center()
                .gap(px(lengths::S_1))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .children(tabs),
        )
    }

    fn actions(&self, cx: &App) -> impl IntoElement {
        let layout = self.layout.read(cx);
        let project = layout.layout(cx).panel.project.visible;
        let operations = layout.operations_visible();
        let connections = CONNECTION_MODES.contains(&self.mode.read(cx).active());
        let panel_label = if connections {
            common::MODULE_CONNECTIONS_LABEL
        } else {
            common::MODULE_REPOSITORIES_LABEL
        };
        let named = |testid: &'static str, message: Message, glyph: &'static str| {
            let label = SharedString::from(t(cx, message, &[]));
            (
                title_button(testid, label.clone(), glyph),
                tooltip_card(label),
            )
        };
        let tipped = |(button, card): (ActionButton, _), id: ShortcutId| {
            button.tooltip(kira_ui::overlay::TooltipCard::shortcut(card, chord(id, cx)))
        };

        let toggle_project = {
            let store = self.layout.clone();
            tipped(
                named(
                    "toggle-project-panel",
                    panel_label,
                    if project {
                        "layout-sidebar-left"
                    } else {
                        "layout-sidebar-left-off"
                    },
                ),
                ShortcutId::ViewToggleProjectPanel,
            )
            .pressed(project)
            .on_press(move |_, cx| store.update(cx, |s, cx| s.toggle_project_panel(cx)))
        };
        let toggle_operations = {
            let store = self.layout.clone();
            tipped(
                named(
                    "toggle-operations-panel",
                    common::MODULE_OPERATIONS_LABEL,
                    if operations {
                        "layout-panel"
                    } else {
                        "layout-panel-off"
                    },
                ),
                ShortcutId::ViewToggleOperationsPanel,
            )
            .pressed(operations)
            .on_press(move |_, cx| store.update(cx, |s, cx| s.toggle_operations_panel(cx)))
        };
        let settings = {
            let key = self.key.clone();
            tipped(
                named(
                    "open-settings",
                    common::MODULE_SETTINGS_LABEL,
                    "settings-gear",
                ),
                ShortcutId::AppSettings,
            )
            .on_press(move |_, cx| open_settings(&key, cx))
        };
        let new_window = tipped(
            named(
                "new-window",
                workbench::TITLE_BAR_NEW_WINDOW_LABEL,
                "empty-window",
            ),
            ShortcutId::WindowNew,
        )
        .on_press(|_, cx| open_window(cx));

        mark(
            "titlebar-actions",
            div()
                .flex()
                .items_center()
                .gap(px(lengths::S_1))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(self.hosts.clone())
                .child(toggle_project)
                .child(toggle_operations)
                .child(settings)
                .children(keep_awake(cx))
                .child(new_window),
        )
    }
}

/// Absent where the machine cannot be kept awake.
fn keep_awake(cx: &App) -> Option<ActionButton> {
    let store = Shared::<KeepAwake>::try_get(cx)?;
    let status = store.read(cx).status(cx);
    if !status.supported {
        return None;
    }
    let tip = if !status.error.is_empty() {
        let args = [("error", status.error.as_str().into())];
        t(cx, workbench::TITLE_BAR_KEEP_AWAKE_FAILED_ERROR, &args)
    } else if status.manual {
        t(cx, workbench::TITLE_BAR_ALLOW_SLEEP_TOOLTIP, &[])
    } else {
        t(cx, workbench::TITLE_BAR_KEEP_AWAKE_TOOLTIP, &[])
    };
    let name = t(cx, workbench::TITLE_BAR_KEEP_AWAKE_TOOLTIP, &[]);
    Some(
        title_button("toggle-keep-awake", name.into(), "coffee")
            .pressed(status.manual)
            .tooltip(tooltip_card(tip))
            .on_press(move |_, cx| {
                store.update(cx, |s, cx| s.set_manual(!status.manual, cx));
            }),
    )
}

fn title_button(testid: &'static str, name: SharedString, glyph: &'static str) -> ActionButton {
    action_button(testid)
        .name(name)
        .variant(ButtonVariant::Title)
        .size(ButtonSize::Title)
        .content(title_glyph(glyph))
}

/// The title bar draws its glyphs at their design size, as the web's.
fn title_glyph(glyph: &'static str) -> Div {
    div()
        .size(px(lengths::ICON_BOX))
        .flex()
        .items_center()
        .justify_center()
        .child(icon(glyph).size(lengths::ICON_BOX))
}

impl Render for TitleBar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let words = div()
            .min_w_0()
            .truncate()
            .text_scale(TextSize::Md)
            .font_weight(FontWeight::MEDIUM)
            .child(text(t(cx, common::PRODUCT_KIRA_SPACE_LABEL, &[])));
        // Icon and words share the mark, as the web's.
        let title = mark(
            "titlebar-app-title",
            div()
                .id("titlebar-app-title")
                .overflow_hidden()
                .track_scroll(&self.title_scroll)
                .flex()
                .items_center()
                .gap(px(lengths::S_3))
                .min_w_0()
                .child(
                    img(self.icon.clone())
                        .size(px(APP_ICON_SIZE))
                        .flex_none()
                        .rounded(px(APP_ICON_SIZE * 0.2237)),
                )
                .child(words),
        )
        .scroll(&self.title_scroll);
        if self.win.role(cx) == WindowRole::OpenedFiles {
            return mark(
                "titlebar",
                div()
                    .flex()
                    .items_center()
                    .size_full()
                    .pl(px(lengths::TITLEBAR_INSET_LEFT))
                    .bg(colours::BG_CHROME.hsla())
                    .child(mark(
                        "opened-files-title",
                        div().child(text(t(cx, space::OPENED_FILES_WINDOW_TITLE, &[]))),
                    )),
            )
            .into_any_element();
        }
        // The switcher sits on the bar's own centre, whatever stands left and right of it.
        let switcher = div()
            .absolute()
            .top_0()
            .bottom_0()
            .left_0()
            .right_0()
            .flex()
            .items_center()
            .justify_center()
            .child(self.switcher(cx));
        let bar = div()
            .relative()
            .flex()
            .items_center()
            .size_full()
            .pl(px(lengths::TITLEBAR_INSET_LEFT))
            .pr(px(lengths::S_3))
            .bg(colours::BG_CHROME.hsla());
        mark(
            "titlebar",
            window_drag(bar, "titlebar", window, cx)
                .child(title)
                .child(switcher)
                .child(div().ml_auto().child(self.actions(cx))),
        )
        .into_any_element()
    }
}
