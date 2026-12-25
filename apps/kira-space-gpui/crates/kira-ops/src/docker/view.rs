//! The main area: why the engine is out of reach, the selection's detail, else the overview.

use gpui::{
    AnyElement, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    Styled as _, Subscription, Window, div,
};
use kira_core::slices::SliceWindow;
use kira_ui::mark::mark;
use kira_ui::scale::BODY_LINE;

use super::detail::ContainerView;
use super::overview::OverviewView;
use super::resource::resource_detail;
use super::store::{Docker, Kind};
use super::unavailable::unavailable_state;

pub struct DockerView {
    store: Entity<Docker>,
    overview: Option<Entity<OverviewView>>,
    container: Option<Entity<ContainerView>>,
    _subscription: Subscription,
}

impl DockerView {
    pub fn new(win: &SliceWindow, cx: &mut Context<Self>) -> Self {
        let store = Docker::of(&win.key, &win.stores.mode, cx);
        let subscription = cx.observe(&store, |_, _, cx| cx.notify());
        Self {
            store,
            overview: None,
            container: None,
            _subscription: subscription,
        }
    }

    fn content(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let docker_store = self.store.read(cx);
        let status = docker_store.status(cx);
        if let Some(status) = status.filter(|s| s.state == "unavailable").cloned() {
            self.container = None;
            self.overview = None;
            return unavailable_state(&self.store, &status, cx);
        }
        match docker_store.selection.clone() {
            Some(selection) if selection.kind == Kind::Container => {
                self.overview = None;
                if self
                    .container
                    .as_ref()
                    .is_some_and(|c| c.read(cx).id() != selection.id)
                {
                    self.container = None;
                }
                let store = self.store.clone();
                self.container
                    .get_or_insert_with(|| {
                        cx.new(|cx| ContainerView::new(store, selection.id.clone(), cx))
                    })
                    .clone()
                    .into_any_element()
            }
            Some(selection) => {
                self.container = None;
                self.overview = None;
                resource_detail(&self.store, &selection, window, cx)
            }
            None => {
                self.container = None;
                let store = self.store.clone();
                self.overview
                    .get_or_insert_with(|| cx.new(|cx| OverviewView::new(store, cx)))
                    .clone()
                    .into_any_element()
            }
        }
    }
}

impl Render for DockerView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = self.content(window, cx);
        // The web's body line height, for every size below.
        let frame = div()
            .size_full()
            .min_h_0()
            .line_height(gpui::relative(BODY_LINE));
        mark("docker-view", frame.child(content))
    }
}
