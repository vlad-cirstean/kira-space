//! Shells inside a container: the sessions of each, and the terminal transport behind them. The
//! screen and its output belong to the terminals store.

use gpui_component::{h_flex, v_flex};
use kira_ui::controls::tool_button;
use kira_ui::layout::{grow, row};
use kira_ui::scale::EXEC_CHIP_MAX_W;
use kira_ui::scale::Space;
use std::collections::HashMap;
use std::rc::Rc;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, Context, Entity, IntoElement, ParentElement as _, Styled as _, div, px,
};
use kira_core::ids::new_uuid;
use kira_core::terminals::transport::{Opened, Sent};
use kira_core::terminals::{Launch, TerminalStore, Transport};
use kira_core::text::t;
use kira_i18n::messages::catalog::{common, docker};
use kira_query::client;
use kira_terminal::TerminalView;
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button, empty_state};
use kira_ui::mark::mark;
use kira_ui::style::{KiraStyle as _, TextSize, Truncate};
use kira_ui::tokens::colours;
use kira_wire::Channel;
use kira_wire::bridge as b;
use kira_wire::channels as w;
use kira_wire::docker::{ExecCloseArgs, ExecOpenArgs, ExecResizeArgs, ExecWriteArgs};
use kira_wire::terminal::Event;

use super::store::{Docker, send};

pub(super) struct ExecSession {
    id: String,
    container_id: String,
    number: usize,
    view: Entity<TerminalView>,
}

/// Sessions live as long as the window's Docker state: a module or tab switch keeps them.
#[derive(Default)]
pub(super) struct Execs {
    sessions: Vec<ExecSession>,
    /// The session each container shows.
    shown: HashMap<String, String>,
}

struct ExecShell {
    container_id: String,
    window_key: String,
}

impl Transport for ExecShell {
    fn feed(&self) -> Channel<Event> {
        w::DOCKER_EXEC
    }

    fn open(&self, launch: &Launch, cx: &mut App) -> Opened {
        let args = ExecOpenArgs {
            window_key: self.window_key.clone(),
            terminal_id: launch.tab_id.clone(),
            container_id: self.container_id.clone(),
            cols: launch.cols,
            rows: launch.rows,
        };
        let call = client::call(b::DOCKER_SERVICE_EXEC_OPEN, (args,), cx);
        Box::pin(async move { call.wait().await.map(|opened| opened.shell) })
    }

    fn write(&self, terminal_id: &str, bytes: Vec<u8>, cx: &mut App) -> Sent {
        let args = ExecWriteArgs {
            terminal_id: terminal_id.to_owned(),
            data: STANDARD.encode(bytes),
        };
        let call = client::call(b::DOCKER_SERVICE_EXEC_WRITE, (args,), cx);
        Box::pin(call.wait())
    }

    fn resize(&self, terminal_id: &str, cols: i64, rows: i64, cx: &mut App) {
        let args = ExecResizeArgs {
            terminal_id: terminal_id.to_owned(),
            cols,
            rows,
        };
        send(b::DOCKER_SERVICE_EXEC_RESIZE, (args,), cx);
    }

    fn close(&self, terminal_id: &str, cx: &mut App) {
        let args = ExecCloseArgs {
            terminal_id: terminal_id.to_owned(),
        };
        send(b::DOCKER_SERVICE_EXEC_CLOSE, (args,), cx);
    }
}

impl Docker {
    fn exec_open(&mut self, container_id: &str, cx: &mut Context<Self>) {
        let id = format!("docker-exec:{}", new_uuid());
        let number = 1 + self
            .execs
            .sessions
            .iter()
            .filter(|s| s.container_id == container_id)
            .map(|s| s.number)
            .max()
            .unwrap_or(0);
        let shell = Rc::new(ExecShell {
            container_id: container_id.to_owned(),
            window_key: self.window_key.clone(),
        });
        TerminalStore::shared(cx).update(cx, |store, cx| store.use_transport(&id, shell, cx));
        let view = TerminalView::new(id.clone(), cx);
        let launch = Launch {
            tab_id: id.clone(),
            window_key: self.window_key.clone(),
            launch_kind: "shell".to_owned(),
            ..Launch::default()
        };
        view.update(cx, |view, _| view.set_launch(launch));
        self.execs.shown.insert(container_id.to_owned(), id.clone());
        self.execs.sessions.push(ExecSession {
            id,
            container_id: container_id.to_owned(),
            number,
            view,
        });
        cx.notify();
    }

    fn exec_close(&mut self, id: &str, cx: &mut Context<Self>) {
        self.execs.sessions.retain(|s| s.id != id);
        TerminalStore::shared(cx).update(cx, |store, cx| store.close(id, cx));
        cx.notify();
    }

    /// Closes every shell of a container that is gone.
    pub(super) fn exec_close_all(&mut self, container_id: &str, cx: &mut Context<Self>) {
        let ids: Vec<String> = self
            .execs
            .sessions
            .iter()
            .filter(|s| s.container_id == container_id)
            .map(|s| s.id.clone())
            .collect();
        for id in ids {
            self.exec_close(&id, cx);
        }
    }

    fn exec_show(&mut self, container_id: &str, id: &str, cx: &mut Context<Self>) {
        self.execs
            .shown
            .insert(container_id.to_owned(), id.to_owned());
        cx.notify();
    }
}

fn new_session(store: &Entity<Docker>, container_id: &str, cx: &App) -> impl IntoElement + use<> {
    let (store, container_id) = (store.clone(), container_id.to_owned());
    action_button("docker-exec-new")
        .icon("add")
        .label(t(cx, common::NEW_SESSION_LABEL, &[]))
        .variant(ButtonVariant::Toolbar)
        .on_press(move |_, cx| {
            store.update(cx, |s, cx| s.exec_open(&container_id, cx));
        })
}

/// The Terminal tab of a running container: one chip per session, the shown one's screen below.
pub(super) fn exec_pane(store: &Entity<Docker>, container_id: &str, cx: &App) -> AnyElement {
    let execs = &store.read(cx).execs;
    let sessions: Vec<&ExecSession> = execs
        .sessions
        .iter()
        .filter(|s| s.container_id == container_id)
        .collect();
    let shown = execs
        .shown
        .get(container_id)
        .and_then(|id| sessions.iter().find(|s| &s.id == id))
        .or_else(|| sessions.first())
        .copied();
    let Some(shown) = shown else {
        let empty = empty_state(t(cx, docker::EXEC_NONE_EMPTY, &[]))
            .icon("terminal")
            .description(t(cx, docker::EXEC_NONE_EMPTY_HINT, &[]))
            .fill(true)
            .child(new_session(store, container_id, cx));
        return mark(
            "docker-exec",
            div()
                .size_full()
                .child(mark("docker-exec-empty", div().size_full().child(empty))),
        )
        .into_any_element();
    };
    let chips = sessions.iter().map(|session| {
        let title = t(
            cx,
            docker::EXEC_SESSION_TITLE,
            &[("n", (session.number as i64).into())],
        );
        let active = session.id == shown.id;
        let (show_store, container, id) =
            (store.clone(), container_id.to_owned(), session.id.clone());
        let select = action_button("docker-exec-select")
            .label(title.clone())
            .variant(ButtonVariant::Ghost)
            .size(ButtonSize::KiraSnug)
            .focus_key(format!("docker-exec-select-{}", session.id))
            .on_press(move |_, cx| {
                show_store.update(cx, |s, cx| s.exec_show(&container, &id, cx));
            });
        let (close_store, id) = (store.clone(), session.id.clone());
        let close = tool_button(
            "docker-exec-close",
            "close",
            t(
                cx,
                common::TAB_CLOSE_TOOLTIP,
                &[("title", title.clone().into())],
            ),
        )
        .size(ButtonSize::IconSm)
        .focus_key(format!("docker-exec-close-{}", session.id))
        .on_press(move |_, cx| {
            close_store.update(cx, |s, cx| s.exec_close(&id, cx));
        });
        mark(
            "docker-exec-chip",
            h_flex()
                .flex_none()
                .max_w(px(EXEC_CHIP_MAX_W))
                .truncated(Truncate::End)
                .radius_sm()
                .text_scale(TextSize::Md)
                .when(active, |el| el.bg(colours::BG_ELEVATED.hsla()))
                .child(select)
                .child(close),
        )
        .into_any_element()
    });
    let bar = row(Space::S1)
        .flex_none()
        .pad_x(Space::S2)
        .pad_y(Space::S1)
        .children(chips.collect::<Vec<_>>())
        .child(new_session(store, container_id, cx));
    mark(
        "docker-exec",
        v_flex().size_full().child(bar).child(mark(
            "docker-exec-pane",
            grow().min_h_0().child(shown.view.clone()),
        )),
    )
    .into_any_element()
}
