//! A window holding the graph tab of one repository over a fake backend.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AppContext as _, Entity, ParentElement as _, Render, Styled as _, TestAppContext,
    UpdateGlobal as _, VisualTestContext, div,
};
use kira_backend::Backend;
use kira_backend::fake::Fake;
use kira_core::behaviour::view_state::KeptState;
use kira_core::clock::Clock;
use kira_core::commands::Commands;
use kira_core::layout::LayoutStore;
use kira_core::mode::ModeStore;
use kira_core::persisted::{MemoryStorage, Persisted};
use kira_core::repos::CodeRepos;
use kira_core::settings::SettingsStore;
use kira_core::slices::{Slice as _, SliceWindow};
use kira_core::stores::Shared;
use kira_core::tabs::access::TabStores;
use kira_core::tabs::kinds::REPO_GRAPH;
use kira_core::tabs::store::TabsStore;
use kira_core::view::overlays::OverlayRegistry;
use kira_core::view::window_boot::WindowStores;
use kira_core::windows::{FlushWiring, WindowIdentity, WindowRole};
use kira_core::workspace::WorkspaceStore;
use kira_git::GitSlice;
use kira_git_state::session::{GitSession, GitSessions, SessionRelease};
use kira_query::{client, hub};
use kira_ui::mark::record::{self, Child, Node};
use kira_wire::model::{CodeRepo, TabRecord};
use kira_wire::{Empty, bridge, gitclient, gitrpc};
use serde_json::json;

pub(crate) const REPO: &str = "r";

/// The graph tab with its frame recorded, so the test reads where each row was painted.
struct Host(gpui::AnyView);

impl Render for Host {
    fn render(
        &mut self,
        _: &mut gpui::Window,
        _: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        record::frame(div().size_full().child(self.0.clone()))
    }
}

/// The answers every mounted tab asks for before it opens its repository.
pub(crate) fn answer_boot(fake: &Fake) {
    fake.on(bridge::GIT_SERVICE_RESET_WINDOW, |_| Ok(Empty::default()));
    fake.on(bridge::GIT_SERVICE_APP_INIT, |_| {
        Ok(gitrpc::AppInitResult {
            git: gitclient::GitStatus {
                kind: "ok".into(),
                ..Default::default()
            },
            ..Default::default()
        })
    });
}

/// The first marked node of `testid`.
pub(crate) fn find(children: &[Child], testid: &str) -> Option<Node> {
    children.iter().find_map(|child| match child {
        Child::Node(n) if n.testid == testid => Some(Node::clone(n)),
        Child::Node(n) => find(&n.children, testid),
        Child::Text(_) => None,
    })
}

/// Mounts the tab; `fake` already answers what the test needs.
pub(crate) fn mount<'a>(
    fake: &Arc<Fake>,
    cx: &'a mut TestAppContext,
) -> (Entity<GitSession>, &'a mut VisualTestContext) {
    cx.update(|cx| {
        gpui_component::init(cx);
        Clock::install_system(cx);
        Persisted::set_global(
            cx,
            Persisted(Rc::new(MemoryStorage::new(Default::default()))),
        );
        let backend: Arc<dyn Backend> = fake.clone();
        client::install(backend.clone(), cx);
        hub::install(backend.events(), cx);
        SettingsStore::install(cx);
        FlushWiring::install(cx);
        TabStores::install(cx);
        Commands::install(cx);
        OverlayRegistry::install(cx);
        cx.set_global(KeptState::default());
        let repos = cx.new(|_| {
            let mut repos = CodeRepos::default();
            repos.records = vec![CodeRepo {
                id: REPO.into(),
                name: REPO.into(),
                root: "/r".into(),
                ..Default::default()
            }];
            repos
        });
        Shared::install(repos, cx);
    });
    let made = Rc::new(RefCell::new(None));
    let out = made.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let identity = WindowIdentity::new("w1", WindowRole::Main);
        let mode = cx.new(|cx| ModeStore::new("w1", cx));
        let layout = cx.new(LayoutStore::new);
        let tabs = cx.new(|cx| TabsStore::new(identity.clone(), GitSlice.tab_kinds(), cx));
        let workspace = cx.new(|cx| {
            let release = Rc::new(SessionRelease);
            WorkspaceStore::new(identity, tabs.clone(), mode.clone(), release, cx)
        });
        let win = SliceWindow {
            key: "w1".into(),
            stores: WindowStores {
                mode,
                layout,
                tabs,
                workspace,
            },
        };
        let tab = TabRecord {
            id: "graph".into(),
            connection_id: None,
            path: "/r".into(),
            kind: REPO_GRAPH.to_owned(),
            state: json!({}),
            order: 0,
            active: true,
            workspace_id: Some(REPO.into()),
        };
        let Some(view) = GitSlice.tab_view(&tab, &win, window, cx) else {
            panic!("no graph tab");
        };
        *out.borrow_mut() = Some(GitSessions::of("w1", REPO, "/r", cx));
        Host(view)
    });
    let Some(session) = made.borrow_mut().take() else {
        panic!("no session");
    };
    cx.run_until_parked();
    (session, cx)
}
