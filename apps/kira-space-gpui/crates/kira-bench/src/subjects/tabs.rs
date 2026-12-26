//! Tabs the app's slices build, over a connected fake backend that answers their reads, opened and
//! closed through a window's tab store as the app does it.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::{Context as _, Result, ensure};
use gpui::{AnyView, App, AppContext as _, Entity, Task, Window};
use kira_api::ApiSlice;
use kira_core::layout::LayoutStore;
use kira_core::mode::ModeStore;
use kira_core::slices::{Slice, SliceWindow};
use kira_core::tabs::OpenTab;
use kira_core::tabs::access::TabStores;
use kira_core::tabs::store::TabsStore;
use kira_core::view::window_boot::WindowStores;
use kira_core::windows::{WindowIdentity, WindowRole};
use kira_core::workspace::WorkspaceStore;
use kira_data::DataSlice;
use kira_git_state::session::SessionRelease;
use kira_studio::connections::Connections;
use kira_studio::engine::{self, Engine, EngineError};
use kira_wire::bridge::{
    CONNECTIONS_SERVICE_LIST, CONNECTIONS_SERVICE_SECRETS_STATUS, CONNECTIONS_SERVICE_STATES,
    SecretStorageStatus, TREE_SERVICE_DEFINITION,
};
use kira_wire::model::{ConnectionState, ConnectionSummary, ObjectDefinition};
use kira_wire::tree::DefinitionResult;
use serde_json::{Value, json};

use super::graph::app_stores;
use super::terminal::fake_shell;

const WINDOW: &str = "bench";
const CONNECTION: &str = "bench-connection";
/// The Go encoder's golden replies, one per paged kind.
const DOCUMENTS: &[u8] = include_bytes!(
    "../../../../../kira-space/internal/adapterhost/testdata/frames/document-cursor.bin"
);
const MESSAGES: &[u8] = include_bytes!(
    "../../../../../kira-space/internal/adapterhost/testdata/frames/stream-novisibility.bin"
);

/// Answers every page read with the golden frame of the tab being opened.
#[derive(Default)]
struct Pages {
    frame: Cell<&'static [u8]>,
    /// Reads answered to document and to stream tabs.
    served: [Cell<usize>; 2],
}

impl Engine for Pages {
    fn request(&self, _: &str, _: Value, _: &mut App) -> Task<Result<Vec<u8>, EngineError>> {
        let frame = self.frame.get();
        let served = &self.served[usize::from(frame == MESSAGES)];
        served.set(served.get() + 1);
        Task::ready(Ok(frame.to_vec()))
    }
}

pub(super) struct Tabs {
    win: SliceWindow,
    pages: Rc<Pages>,
    definitions: Arc<AtomicUsize>,
}

/// The connection every tab is on, as the backend lists it, and its definition.
fn connected(definitions: &Arc<AtomicUsize>, cx: &mut App) {
    let fake = fake_shell(cx);
    fake.on(CONNECTIONS_SERVICE_LIST, |_| {
        Ok(vec![ConnectionSummary {
            id: CONNECTION.into(),
            name: "Bench".into(),
            kind: "kafka".into(),
            ..ConnectionSummary::default()
        }])
    });
    fake.on(CONNECTIONS_SERVICE_STATES, |_| {
        Ok(vec![ConnectionState {
            connection_id: CONNECTION.into(),
            status: "connected".into(),
            ..ConnectionState::default()
        }])
    });
    fake.on(CONNECTIONS_SERVICE_SECRETS_STATUS, |_| {
        Ok(SecretStorageStatus::default())
    });
    let asked = definitions.clone();
    fake.on(TREE_SERVICE_DEFINITION, move |_| {
        asked.fetch_add(1, Ordering::Relaxed);
        Ok(DefinitionResult {
            definition: ObjectDefinition {
                language: "sql".into(),
                statements: vec!["CREATE TABLE bench (id integer NOT NULL)".into(); 200],
                ..ObjectDefinition::default()
            },
            ..DefinitionResult::default()
        })
    });
    Connections::shared(cx)
        .update(cx, |connections, cx| connections.hydrate(cx))
        .detach();
}

impl Tabs {
    pub(super) fn install(window: &mut Window, cx: &mut App) -> Self {
        let definitions = Arc::new(AtomicUsize::new(0));
        connected(&definitions, cx);
        app_stores(cx);
        let pages = Rc::new(Pages::default());
        engine::install(pages.clone(), cx);
        let identity = WindowIdentity::new(WINDOW, WindowRole::Main);
        let mode = cx.new(|cx| ModeStore::new(WINDOW, cx));
        let layout = cx.new(LayoutStore::new);
        let mut kinds = DataSlice.tab_kinds();
        kinds.extend(ApiSlice.tab_kinds());
        let tabs: Entity<TabsStore> = cx.new(|cx| TabsStore::new(identity.clone(), kinds, cx));
        TabStores::register(WINDOW, tabs.clone(), cx);
        let release = Rc::new(SessionRelease);
        let workspace =
            cx.new(|cx| WorkspaceStore::new(identity, tabs.clone(), mode.clone(), release, cx));
        DataSlice.window_hosts(
            &SliceWindow {
                key: WINDOW.into(),
                stores: WindowStores {
                    mode: mode.clone(),
                    layout: layout.clone(),
                    tabs: tabs.clone(),
                    workspace: workspace.clone(),
                },
            },
            window,
            cx,
        );
        let win = SliceWindow {
            key: WINDOW.into(),
            stores: WindowStores {
                mode,
                layout,
                tabs,
                workspace,
            },
        };
        Self {
            win,
            pages,
            definitions,
        }
    }

    pub(super) fn builds(&self, kind: &str) -> bool {
        matches!(
            kind,
            "console" | "definition" | "document" | "stream" | "http-request"
        )
    }

    /// The view of a new tab of `kind` and the tab's id.
    pub(super) fn open(
        &self,
        kind: &str,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<(AnyView, String)> {
        self.pages.frame.set(match kind {
            "document" => DOCUMENTS,
            _ => MESSAGES,
        });
        let request = OpenTab {
            kind: kind.to_owned(),
            connection_id: (kind != "http-request").then(|| CONNECTION.to_owned()),
            path: "database:bench/table:bench".into(),
            state: match kind {
                "console" => json!({ "text": "SELECT * FROM bench;\n".repeat(200) }),
                _ => Value::Null,
            },
            workspace_id: None,
            reuse: false,
            preview: false,
            preview_cohort: false,
            replace: None,
        };
        let tabs = self.win.stores.tabs.clone();
        let id = tabs.update(cx, |tabs, cx| tabs.open(request, cx)).id;
        let tab = tabs.read(cx).tab(&id).cloned().context("the opened tab")?;
        let view = DataSlice
            .tab_view(&tab, &self.win, window, cx)
            .or_else(|| ApiSlice.tab_view(&tab, &self.win, window, cx))
            .context("a slice builds the kind")?;
        Ok((view, id))
    }

    pub(super) fn close(&self, id: &str, cx: &mut App) {
        self.win
            .stores
            .tabs
            .update(cx, |tabs, cx| tabs.close_tab(id, cx).detach());
    }

    /// An empty view would free too easily to mean anything: each kind read what it shows.
    pub(super) fn ensure_loaded(&self, each: usize) -> Result<()> {
        let [documents, streams] = [0, 1].map(|at| self.pages.served[at].get());
        let definitions = self.definitions.load(Ordering::Relaxed);
        ensure!(
            documents >= each,
            "{documents} pages read for {each} document tabs"
        );
        ensure!(
            streams >= each,
            "{streams} pages read for {each} stream tabs"
        );
        ensure!(
            definitions >= each,
            "{definitions} definitions read for {each} tabs"
        );
        Ok(())
    }
}
