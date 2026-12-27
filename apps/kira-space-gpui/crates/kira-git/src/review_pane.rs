//! The review view as the pane of another slice's window, locked to one branch and base, and the
//! navigator diff tabs ask for the adjacent file.

use std::rc::Rc;

use gpui::{
    AnyView, App, AppContext as _, BorrowAppContext as _, Context, Entity, Subscription,
    WeakEntity, Window,
};
use kira_core::work::review_nav::{Direction, ReviewNavigation, ReviewNavigator};
use kira_core::work::review_pane::{
    FileOrigin, ReviewPane, ReviewPaneRef, ReviewPaneSlot, WorkingSection,
};

use crate::review::{Lock, Place, ReviewView};

pub(crate) fn provide(cx: &mut App) {
    cx.set_global(ReviewPaneSlot(Rc::new(build)));
}

fn build(at: ReviewPaneRef, window: &mut Window, cx: &mut App) -> Rc<dyn ReviewPane> {
    let lock = Lock {
        branch: at.branch,
        base: (!at.base.is_empty()).then_some(at.base),
    };
    let view = cx.new(|cx| {
        let place = Place {
            window_key: &at.window_key,
            code_repo_id: &at.code_repo_id,
            known_repo_id: &at.git_repo_id,
            root: &at.root,
            repos: None,
        };
        ReviewView::new(place, at.tabs, Some(lock), window, cx)
    });
    Rc::new(Pane(view))
}

struct Pane(Entity<ReviewView>);

impl ReviewPane for Pane {
    fn view(&self) -> AnyView {
        self.0.clone().into()
    }

    fn refresh(&self, cx: &mut App) {
        self.0.update(cx, ReviewView::refresh);
    }

    fn select_file(&self, path: &str, origin: FileOrigin, cx: &mut App) {
        self.0
            .update(cx, |view, cx| view.select_file(path, origin, cx));
    }

    fn reveal_file(&self, origin: FileOrigin, path: &str, cx: &mut App) {
        self.0
            .update(cx, |view, cx| view.reveal_file(origin, path, cx));
    }

    fn committed_paths(&self, cx: &App) -> Vec<String> {
        self.0.read(cx).committed_paths(cx)
    }

    fn set_working(&self, section: Option<WorkingSection>, cx: &mut App) {
        self.0.update(cx, |view, cx| view.set_working(section, cx));
    }

    fn open_comments(&self, cx: &App) -> usize {
        let comments = self.0.read(cx).comments.read(cx);
        comments
            .comments()
            .iter()
            .filter(|c| c.state == "open")
            .count()
    }

    fn reload_comments(&self, cx: &mut App) {
        let comments = self.0.read(cx).comments.clone();
        comments.update(cx, |comments, cx| comments.reload(cx));
    }

    fn on_comments(&self, run: Box<dyn Fn(&mut App)>, cx: &mut App) -> Subscription {
        let comments = self.0.read(cx).comments.clone();
        cx.observe(&comments, move |_, cx| run(cx))
    }

    fn on_change(&self, run: Box<dyn Fn(&mut App)>, cx: &mut App) -> Subscription {
        cx.observe(&self.0, move |_, cx| run(cx))
    }
}

impl ReviewView {
    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.files.update(cx, |files, cx| files.reload(cx));
        self.review.update(cx, |review, cx| review.check_now(cx));
    }

    pub(crate) fn committed_paths(&self, cx: &App) -> Vec<String> {
        let files = self.files.read(cx).files();
        files.iter().map(|e| e.change.path.clone()).collect()
    }

    pub(crate) fn select_file(&mut self, path: &str, origin: FileOrigin, cx: &mut Context<Self>) {
        self.set_cursor(origin, path.to_owned(), cx);
        match origin {
            FileOrigin::Committed => self
                .files
                .update(cx, |files, cx| files.select(path, false, cx)),
            FileOrigin::Working => {
                if let Some(section) = &self.working.section {
                    let on_open = section.on_open.clone();
                    on_open(path, false, cx);
                }
            }
        }
    }

    fn reveal_file(&mut self, origin: FileOrigin, path: &str, cx: &mut Context<Self>) {
        let listed = match origin {
            FileOrigin::Committed => self
                .files
                .read(cx)
                .files()
                .iter()
                .any(|e| e.change.path == path),
            FileOrigin::Working => self.has_working(path),
        };
        if !listed {
            return;
        }
        if origin == FileOrigin::Committed {
            self.files.update(cx, |files, cx| files.follow(path, cx));
        }
        self.set_cursor(origin, path.to_owned(), cx);
    }
}

struct Navigator(WeakEntity<ReviewView>);

impl ReviewNavigator for Navigator {
    fn adjacent_file(&self, path: &str, dir: Direction, cx: &App) -> Option<String> {
        let view = self.0.upgrade()?;
        let order = view.read(cx).files_pane.tree.read(cx).ordered_paths();
        let at = order.iter().position(|p| p == path)?;
        let next = match dir {
            Direction::Next => at + 1,
            Direction::Previous => at.checked_sub(1)?,
        };
        order.get(next).cloned()
    }

    fn select_file(&self, path: &str, cx: &mut App) {
        self.0
            .update(cx, |view, cx| {
                view.select_file(path, FileOrigin::Committed, cx)
            })
            .ok();
    }
}

/// Registers the view for its window and repository while it lives.
pub(crate) fn navigate(window_key: &str, code_repo_id: &str, cx: &mut Context<ReviewView>) {
    let navigator = Rc::new(Navigator(cx.weak_entity()));
    cx.default_global::<ReviewNavigation>();
    let token = cx.update_global(|all: &mut ReviewNavigation, _| {
        all.register(window_key, code_repo_id, navigator)
    });
    let (window_key, repo_id) = (window_key.to_owned(), code_repo_id.to_owned());
    cx.on_release(move |_, cx| {
        cx.update_global(|all: &mut ReviewNavigation, _| {
            all.unregister(&window_key, &repo_id, token);
        });
    })
    .detach();
}
