//! What the two panes beside the graph share: whose files they list, the tree and its events.

use gpui::{
    AnyElement, App, AppContext as _, ClipboardItem, Context, Entity, EventEmitter, Pixels, Point,
    Window,
};
use kira_core::clock::Clock;
use kira_core::dialogs::context_menu::{Entry, MenuItem};
use kira_core::tabs::store::TabsStore;
use kira_core::text::t;
use kira_core::view::overlays;
use kira_core::view::query_state::{QueryState, QueryVariant, query_state};
use kira_git_state::host::Host;
use kira_git_state::session::GitSession;
use kira_git_state::view_state::FileListMode;
use kira_i18n::Translator;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, git};
use kira_review::changed::{ChangedFiles, FilesEvent};

pub(crate) enum PaneEvent {
    Say(String),
}

pub(crate) struct PaneFiles {
    pub(crate) session: Entity<GitSession>,
    tabs: Entity<TabsStore>,
    code_repo_id: String,
    pub(crate) tree: Entity<ChangedFiles>,
    /// What the tree was last reset for.
    pub(crate) shown: Option<String>,
    pub(crate) translator: Translator,
}

impl PaneFiles {
    pub(crate) fn new<V>(
        session: Entity<GitSession>,
        tabs: Entity<TabsStore>,
        code_repo_id: &str,
        mode: FileListMode,
        window: &mut Window,
        cx: &mut Context<V>,
    ) -> Self {
        Self {
            session,
            tabs,
            code_repo_id: code_repo_id.to_owned(),
            tree: cx.new(|cx| ChangedFiles::new(mode, window, cx)),
            shown: None,
            translator: Translator::new(Clock::locale(cx).clone()),
        }
    }

    /// Builds the pane `make` gives over a fresh tree of `session`'s files.
    pub(crate) fn mount<P: 'static>(
        session: &Entity<GitSession>,
        tabs: &Entity<TabsStore>,
        code_repo_id: &str,
        mode: FileListMode,
        window: &mut Window,
        cx: &mut App,
        make: fn(PaneFiles, &mut Window, &mut Context<P>) -> P,
    ) -> Entity<P> {
        cx.new(|cx| {
            let files = PaneFiles::new(
                session.clone(),
                tabs.clone(),
                code_repo_id,
                mode,
                window,
                cx,
            );
            make(files, window, cx)
        })
    }

    pub(crate) fn host(&self, cx: &App) -> Option<Host> {
        let session = self.session.read(cx);
        let repo_id = session.repo_id()?;
        Some(session.host(self.tabs.clone(), &self.code_repo_id, repo_id))
    }

    pub(crate) fn path(&self, file: usize, cx: &App) -> Option<String> {
        self.tree.read(cx).file(file).map(|f| f.path.clone())
    }
}

/// A menu row that copies `text` and hands the announcement under `said` to `say`.
pub(crate) fn copy_item(
    id: &'static str,
    label: Message,
    said: Message,
    text: String,
    say: impl Fn(String, &mut App) + 'static,
    cx: &App,
) -> MenuItem {
    let entry = Entry::new(id, t(cx, label, &[]), "copy");
    MenuItem::item(entry, move |cx| {
        cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
        say(t(cx, said, &[]), cx);
    })
}

/// The menu row that copies `path` and hands the announcement to `say`.
pub(crate) fn copy_path_item(
    path: String,
    say: impl Fn(String, &mut App) + 'static,
    cx: &App,
) -> MenuItem {
    copy_item(
        "copyPath",
        common::ACTION_COPY_PATH_LABEL,
        git::COPY_FILE_PATH_ANNOUNCE,
        path,
        say,
        cx,
    )
}

/// What a pane shows until its files are read.
pub(crate) fn pane_loading(cx: &App) -> AnyElement {
    query_state(QueryVariant::Pane, QueryState::Loading, cx).element()
}

pub(crate) trait FilePane: EventEmitter<PaneEvent> + Sized + 'static {
    /// Opens the diff of a listed file.
    fn open_path(&mut self, path: String, pinned: bool, cx: &mut Context<Self>);

    fn open_file(&mut self, file: usize, pinned: bool, cx: &mut Context<Self>) {
        if let Some(path) = self.files().path(file, cx) {
            self.open_path(path, pinned, cx);
        }
    }

    fn files(&self) -> &PaneFiles;

    /// A row offered above "Copy path".
    fn file_row(&self, _path: &str, _cx: &mut Context<Self>) -> Option<MenuItem> {
        None
    }

    fn file_menu(
        &mut self,
        file: usize,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(path) = self.files().path(file, cx) else {
            return;
        };
        let mut items: Vec<MenuItem> = self.file_row(&path, cx).into_iter().collect();
        let view = cx.weak_entity();
        let say = move |message, cx: &mut App| {
            view.update(cx, |_, cx| cx.emit(PaneEvent::Say(message)))
                .ok();
        };
        items.push(copy_path_item(path, say, cx));
        overlays::open_menu(window, at, items, cx);
    }

    /// Only a commit has parents to list its files against.
    fn set_parent(&mut self, _at: usize, _cx: &mut Context<Self>) {}

    fn on_files(
        &mut self,
        _: &Entity<ChangedFiles>,
        event: &FilesEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match *event {
            FilesEvent::Open { file, pinned } => self.open_file(file, pinned, cx),
            FilesEvent::Menu { file, at } => self.file_menu(file, at, window, cx),
            FilesEvent::Parent(at) => self.set_parent(at, cx),
        }
    }
}
