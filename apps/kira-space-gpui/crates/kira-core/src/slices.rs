//! What one area of the app adds to the shell. The app lists its slices: this crate knows none.
//! Every hook has an empty default, so a slice states only what it has.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    AnyView, App, AppContext as _, Context, Entity, Global, IntoElement, ParentElement as _,
    Render, Styled as _, Window, div,
};
use kira_i18n::message::Message;
use kira_wire::model::{SettingsPatch, TabRecord};
use kira_wire::prepared;
use kira_wire::prompts::{Kind, Routed};

use crate::approvals::ApprovalKind;
use crate::boot::BootStep;
use crate::commands::Registration;
use crate::dialogs::context_menu::MenuItem;
use crate::mode::MODES;
use crate::tabs::TabKind;
use crate::tabs::store::TabsStore;
use crate::view::palette::PaletteCommand;
use crate::view::window_boot::WindowStores;
use crate::windows::WindowRole;
use crate::workspace::RepoRelease;

/// The window a hook builds for.
#[derive(Clone)]
pub struct SliceWindow {
    pub key: String,
    pub stores: WindowStores,
}

impl SliceWindow {
    pub fn role(&self, cx: &App) -> WindowRole {
        self.stores.tabs.read(cx).window().role
    }
}

/// Builds one view of a window. Called once per window, at first show.
pub type ViewFactory = Rc<dyn Fn(&SliceWindow, &mut Window, &mut App) -> AnyView>;

pub type NewTabMenu = Rc<dyn Fn(&Entity<TabsStore>, &mut App) -> Vec<MenuItem>>;

/// A prompt the backend routed to this window, as its slice draws it.
pub struct RoutedPrompt {
    pub prompt: Routed,
    /// Whether the window's dialog layer of the prompt is the top one; read each draw.
    pub top: Rc<Cell<bool>>,
    /// Hides the prompt in this window.
    pub hide: Rc<dyn Fn(&mut App)>,
    /// Prompts waiting behind this one; read each draw.
    pub more: Rc<Cell<usize>>,
}

pub type PromptFactory = Rc<dyn Fn(RoutedPrompt, &mut Window, &mut App) -> AnyView>;

/// Opens what an agent prepared in a tab, without running or sending any of it.
pub type PreparedOpener = Rc<dyn Fn(prepared::Item, &SliceWindow, &mut Window, &mut App)>;

/// One module of the workbench.
#[derive(Clone)]
pub struct ModuleDef {
    /// One of [`MODES`].
    pub mode: &'static str,
    pub title: Message,
    pub icon: &'static str,
    /// A full-area module has no side panel and no tabs.
    pub full: bool,
    pub tab_strip: bool,
    pub panel: Option<ViewFactory>,
    /// Shown while the module has no tab.
    pub start: Option<ViewFactory>,
    /// Replaces the tabs and the start view.
    pub main: Option<ViewFactory>,
    /// The items the tab strip's "+" drops down; without them it is a terminal or absent.
    pub new_tab: Option<NewTabMenu>,
}

impl ModuleDef {
    pub fn new(mode: &'static str, title: Message, icon: &'static str) -> Self {
        Self {
            mode,
            title,
            icon,
            full: false,
            tab_strip: true,
            panel: None,
            start: None,
            main: None,
            new_tab: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusSide {
    Left,
    Right,
}

/// One item of the status bar. A view with nothing to say renders nothing.
#[derive(Clone)]
pub struct StatusItem {
    pub side: StatusSide,
    /// Ascending from the left.
    pub order: i32,
    pub view: ViewFactory,
}

/// The changes the settings dialog has not saved yet. A pane edits `patch`; the dialog saves it
/// with `SettingsStore::patch`.
#[derive(Default)]
pub struct SettingsDraft {
    /// The window whose dialog this is, for a pane whose calls name it.
    pub window_key: String,
    pub patch: SettingsPatch,
    /// A pane's refused fields, by field name.
    pub errors: BTreeMap<&'static str, String>,
}

pub type PaneFactory = Rc<dyn Fn(Entity<SettingsDraft>, &mut Window, &mut App) -> AnyView>;

#[derive(Clone)]
pub struct SettingsPane {
    /// One of `settings::SECTIONS`.
    pub section: &'static str,
    /// Ascending within a section.
    pub order: i32,
    pub view: PaneFactory,
}

pub trait Slice {
    fn name(&self) -> &'static str;

    fn tab_kinds(&self) -> Vec<Rc<dyn TabKind>> {
        Vec::new()
    }

    fn boot_steps(&self) -> Vec<BootStep> {
        Vec::new()
    }

    /// Its command handlers and served [`crate::actions`] for one window, which holds them as long
    /// as it lives. Called once the window's stores exist.
    fn register_commands(
        &self,
        _win: &SliceWindow,
        _window: &mut Window,
        _cx: &mut App,
    ) -> Vec<Registration> {
        Vec::new()
    }

    /// The view of one of its tabs; `None` for a tab of another slice.
    fn tab_view(
        &self,
        _tab: &TabRecord,
        _win: &SliceWindow,
        _window: &mut Window,
        _cx: &mut App,
    ) -> Option<AnyView> {
        None
    }

    /// A strip above one of the tab views, such as a script run's over its terminal. Asked once,
    /// when the tab's view is made.
    fn tab_header(
        &self,
        _tab: &TabRecord,
        _win: &SliceWindow,
        _window: &mut Window,
        _cx: &mut App,
    ) -> Option<AnyView> {
        None
    }

    /// A block under one of the tab views, such as a finished script run's result. Asked once,
    /// when the tab's view is made.
    fn tab_footer(
        &self,
        _tab: &TabRecord,
        _win: &SliceWindow,
        _window: &mut Window,
        _cx: &mut App,
    ) -> Option<AnyView> {
        None
    }

    fn modules(&self) -> Vec<ModuleDef> {
        Vec::new()
    }

    fn title_bar(&self) -> Option<ViewFactory> {
        None
    }

    /// What closing a repository workspace frees of this slice's own.
    fn repo_release(&self) -> Option<Rc<dyn RepoRelease>> {
        None
    }

    /// The panel under the tabs, shown while the window's operations panel is.
    fn bottom_panel(&self) -> Option<ViewFactory> {
        None
    }

    fn status_items(&self) -> Vec<StatusItem> {
        Vec::new()
    }

    fn settings_panes(&self) -> Vec<SettingsPane> {
        Vec::new()
    }

    /// Kind of an approval item, and how its card reads.
    fn approval_kinds(&self) -> Vec<(&'static str, Rc<dyn ApprovalKind>)> {
        Vec::new()
    }

    /// The routed prompt kinds it draws, each with its dialog.
    fn prompts(&self) -> Vec<(Kind, PromptFactory)> {
        Vec::new()
    }

    /// The prepared item kinds it opens.
    fn prepared_openers(&self) -> Vec<(prepared::Kind, PreparedOpener)> {
        Vec::new()
    }

    /// Views over the frame: its dialogs and other layers.
    fn window_hosts(
        &self,
        _win: &SliceWindow,
        _window: &mut Window,
        _cx: &mut App,
    ) -> Vec<AnyView> {
        Vec::new()
    }

    /// The whole body of a window whose role is not the main one, in place of the workbench:
    /// its title bar, content and footer. `None` for a role it does not draw.
    fn window_content(
        &self,
        _win: &SliceWindow,
        _window: &mut Window,
        _cx: &mut App,
    ) -> Option<AnyView> {
        None
    }

    /// Asked each time the palette opens.
    fn palette_commands(&self, _win: &SliceWindow, _cx: &mut App) -> Vec<PaletteCommand> {
        Vec::new()
    }
}

/// What the slices add that another slice draws: set once at start, read by the shell, the
/// settings dialog and the approvals dialog.
#[derive(Clone, Default)]
pub struct Contributions {
    /// In the order of [`MODES`].
    pub modules: Vec<ModuleDef>,
    pub title_bar: Option<ViewFactory>,
    pub bottom_panel: Option<ViewFactory>,
    /// Every slice's, all run for a closed repository.
    pub repo_releases: Vec<Rc<dyn RepoRelease>>,
    /// By `order`.
    pub status_items: Vec<StatusItem>,
    /// By `order`.
    pub settings_panes: Vec<SettingsPane>,
    pub approval_kinds: HashMap<&'static str, Rc<dyn ApprovalKind>>,
    pub prompts: Vec<(Kind, PromptFactory)>,
    pub prepared: Vec<(prepared::Kind, PreparedOpener)>,
}

impl Global for Contributions {}

/// The slices the app lists, in the order it lists them.
#[derive(Clone)]
pub struct Slices(Rc<[Rc<dyn Slice>]>);

/// Set at start, for a window body that draws tabs of other slices.
impl gpui::Global for Slices {}

impl Slices {
    pub fn new(slices: Vec<Rc<dyn Slice>>) -> Self {
        Self(slices.into())
    }

    pub fn tab_kinds(&self) -> Vec<Rc<dyn TabKind>> {
        self.0.iter().flat_map(|slice| slice.tab_kinds()).collect()
    }

    pub fn boot_steps(&self) -> Vec<BootStep> {
        self.0.iter().flat_map(|slice| slice.boot_steps()).collect()
    }

    pub fn register_commands(
        &self,
        win: &SliceWindow,
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<Registration> {
        self.0
            .iter()
            .flat_map(|slice| slice.register_commands(win, window, cx))
            .collect()
    }

    /// The first slice that knows the tab gives its view; the first header offered sits above it.
    pub fn tab_view(
        &self,
        tab: &TabRecord,
        win: &SliceWindow,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyView> {
        let body = self
            .0
            .iter()
            .find_map(|slice| slice.tab_view(tab, win, window, cx))?;
        let header = self
            .0
            .iter()
            .find_map(|slice| slice.tab_header(tab, win, window, cx));
        let footer = self
            .0
            .iter()
            .find_map(|slice| slice.tab_footer(tab, win, window, cx));
        if header.is_none() && footer.is_none() {
            return Some(body);
        }
        let framed = Framed {
            header,
            body,
            footer,
        };
        Some(cx.new(|_| framed).into())
    }

    pub fn window_hosts(
        &self,
        win: &SliceWindow,
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<AnyView> {
        self.0
            .iter()
            .flat_map(|slice| slice.window_hosts(win, window, cx))
            .collect()
    }

    /// The first slice that draws the window's role gives its body.
    pub fn window_content(
        &self,
        win: &SliceWindow,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyView> {
        self.0
            .iter()
            .find_map(|slice| slice.window_content(win, window, cx))
    }

    pub fn palette_commands(&self, win: &SliceWindow, cx: &mut App) -> Vec<PaletteCommand> {
        self.0
            .iter()
            .flat_map(|slice| slice.palette_commands(win, cx))
            .collect()
    }

    pub fn contributions(&self) -> Contributions {
        let mut all = Contributions::default();
        for slice in self.0.iter() {
            all.modules.extend(slice.modules());
            all.title_bar = all.title_bar.or_else(|| slice.title_bar());
            all.bottom_panel = all.bottom_panel.or_else(|| slice.bottom_panel());
            all.repo_releases.extend(slice.repo_release());
            all.status_items.extend(slice.status_items());
            all.settings_panes.extend(slice.settings_panes());
            all.approval_kinds.extend(slice.approval_kinds());
            all.prompts.extend(slice.prompts());
            all.prepared.extend(slice.prepared_openers());
        }
        all.modules
            .sort_by_key(|m| MODES.iter().position(|mode| *mode == m.mode));
        all.status_items.sort_by_key(|item| item.order);
        all.settings_panes.sort_by_key(|pane| pane.order);
        all
    }
}

/// A tab view under its header strip.
struct Framed {
    header: Option<AnyView>,
    body: AnyView,
    footer: Option<AnyView>,
}

impl Render for Framed {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .children(self.header.clone().map(|h| div().flex_none().child(h)))
            .child(div().flex_1().min_h_0().child(self.body.clone()))
            .children(self.footer.clone().map(|f| div().flex_none().child(f)))
    }
}
