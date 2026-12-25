//! The side panel: engine chip, section switch and the section's list.

use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, AppContext as _, ClipboardItem, Context, Entity, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, Point, Render, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, px,
};
use gpui_component::input::InputState;
use kira_core::dialogs::context_menu::{Entry, MenuItem};
use kira_core::slices::SliceWindow;
use kira_core::text::t;
use kira_core::view::overlays::open_menu;
use kira_core::view::panel_search::{PanelSearch, panel_search};
use kira_core::view::tree_panel;
use kira_i18n::messages::catalog::{common, docker};
use kira_ui::controls::{
    ButtonSize, ButtonVariant, DATA_FONT, Tone, action_button, empty_state, spinner, status_dot,
};
use kira_ui::forms::{ToggleItem, ToggleSize, form_checkbox, search_field, toggle_group};
use kira_ui::icon;
use kira_ui::list::{ListHandle, ListRow, RowCtx, virtual_list};
use kira_ui::mark::{mark, text};
use kira_ui::panel::panel;
use kira_ui::style::{KiraStyle as _, TextSize, Truncate, revealed};
use kira_ui::tokens::{colours, lengths};
use kira_wire::docker::{Container, Image, Network, Volume};

use super::common::{
    RowCtl, RowFocus, action_label, endpoint_chip, group_key, icon_button, muted, origin_icon,
    row_body, row_height,
};
use super::restore::restore_banner;
use super::store::{Action, DetailTab, Docker, Kind, Load, Section, Selection};
use super::unavailable::connection_state;
use super::{
    ContainerFilter, ContainerRow, GroupAction, ImageRow, container_empty, container_rows,
    image_empty, image_rows, is_active, network_empty, network_rows, port_label, short_id,
    shows_origin, state_tone, volume_empty, volume_rows,
};

/// The hover group of a list row, whose actions it reveals.
const ROW_GROUP: &str = "docker-row";
/// The web's `rowIndent` step and twisty.
const INDENT: f32 = 14.0;
const TWISTY_W: f32 = 14.0;
/// The count and size or driver columns of a resource row.
const RESOURCE_USED_W: f32 = 24.0;
const RESOURCE_TAIL_W: f32 = 56.0;

pub struct DockerPanel {
    store: Entity<Docker>,
    search: Entity<InputState>,
    show_search: bool,
    switch_scroll: ScrollHandle,
    lists: [ListHandle; 4],
    focus: [RowFocus; 4],
    _subscriptions: Vec<Subscription>,
}

impl PanelSearch for DockerPanel {
    fn search_input(&self) -> &Entity<InputState> {
        &self.search
    }

    fn show_field(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.store.read(cx).ready(cx) {
            return false;
        }
        self.show_search = true;
        true
    }

    fn typed(&mut self, _: &str, cx: &mut Context<Self>) {
        cx.notify();
    }
}

impl DockerPanel {
    pub fn new(win: &SliceWindow, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let store = Docker::of(&win.key, &win.stores.mode, cx);
        let search = cx.new(|cx| InputState::new(window, cx));
        let mut jumps = store.read(cx).jumps;
        let subscriptions = vec![
            cx.observe_in(&store, window, move |this: &mut Self, store, window, cx| {
                let now = store.read(cx).jumps;
                if now != jumps {
                    jumps = now;
                    this.clear_search(window, cx);
                }
                cx.notify();
            }),
            cx.observe(&search, |_, _, cx| cx.notify()),
        ];
        Self {
            store,
            search,
            show_search: false,
            switch_scroll: ScrollHandle::new(),
            lists: std::array::from_fn(|_| ListHandle::keeping_scroll()),
            focus: std::array::from_fn(|_| RowFocus::default()),
            _subscriptions: subscriptions,
        }
    }

    fn query(&self, cx: &App) -> String {
        if self.show_search {
            self.search.read(cx).value().to_string()
        } else {
            String::new()
        }
    }

    fn clear_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search
            .update(cx, |input, cx| input.set_value("", window, cx));
    }

    fn toolbar(&self, ready: bool, selected: bool, cx: &mut Context<Self>) -> [AnyElement; 3] {
        let weak = cx.weak_entity();
        let search_label = t(
            cx,
            if self.show_search {
                common::ACTION_HIDE_SEARCH_LABEL
            } else {
                common::ACTION_SEARCH_LABEL
            },
            &[],
        );
        let search = icon_button("toggle-search", "search", search_label)
            .pressed(self.show_search)
            .disabled(!ready)
            .on_press(move |window, cx| {
                weak.update(cx, |this, cx| {
                    if this.show_search {
                        this.clear_search(window, cx);
                        this.show_search = false;
                    } else {
                        this.open_search(window, cx);
                    }
                    cx.notify();
                })
                .ok();
            });
        let store = self.store.clone();
        let home = icon_button(
            "docker-overview-home",
            "dashboard",
            t(cx, docker::PANEL_ENGINE_OVERVIEW_TOOLTIP, &[]),
        )
        .disabled(!ready || !selected)
        .on_press(move |_, cx| {
            store.update(cx, |s, cx| s.select(None, DetailTab::Overview, cx));
        });
        let refresh = icon_button(
            "docker-refresh",
            "refresh",
            t(cx, common::ACTION_REFRESH_LABEL, &[]),
        )
        .pending(self.store.read(cx).refreshing(cx))
        .on_press(|_, cx| Docker::reread(cx));
        [
            search.into_any_element(),
            home.into_any_element(),
            refresh.into_any_element(),
        ]
    }

    fn sections(&self, cx: &mut Context<Self>) -> AnyElement {
        let docker_store = self.store.read(cx);
        let counts = [
            docker_store.containers(cx).len(),
            docker_store.images(cx).len(),
            docker_store.volumes(cx).len(),
            docker_store.networks(cx).len(),
        ];
        let labels = [
            docker::SECTION_CONTAINERS_LABEL,
            docker::SECTION_IMAGES_LABEL,
            docker::SECTION_VOLUMES_LABEL,
            docker::FIELD_NETWORKS_LABEL,
        ];
        let items = Section::ALL
            .iter()
            .zip(labels)
            .map(|(section, label)| ToggleItem {
                value: SharedString::new_static(section.key()),
                label: t(cx, label, &[]).into(),
                icon: None,
            })
            .collect();
        let counts = counts.iter().map(|n| Some(n.to_string().into())).collect();
        let selected = vec![SharedString::new_static(docker_store.section.key())];
        let weak = cx.weak_entity();
        toggle_group("docker-section", items, selected)
            .counts("docker-section-count", counts)
            .size(ToggleSize::Kira)
            .on_change(move |values, window, cx| {
                let Some(section) = Section::ALL
                    .into_iter()
                    .find(|s| values.first().is_some_and(|v| v.as_ref() == s.key()))
                else {
                    return;
                };
                weak.update(cx, |this, cx| {
                    this.clear_search(window, cx);
                    this.store.update(cx, |s, cx| s.set_section(section, cx));
                })
                .ok();
            })
            .into_any_element()
    }

    fn summary(&self, cx: &mut Context<Self>) -> AnyElement {
        let docker_store = self.store.read(cx);
        let containers = docker_store.containers(cx);
        let running = containers.iter().filter(|c| c.state == "running").count();
        let stopped = containers.len() - running;
        let show_stopped = docker_store.show_stopped;
        let summary = if stopped > 0 {
            t(
                cx,
                docker::PANEL_SUMMARY_STOPPED_LABEL,
                &[("running", running.into()), ("stopped", stopped.into())],
            )
        } else {
            t(
                cx,
                common::STATE_RUNNING_COUNT_STATUS,
                &[("count", running.into())],
            )
        };
        let store = self.store.clone();
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(lengths::S_3))
            .px(px(lengths::S_3))
            .h(px(lengths::CONTROL_H))
            .text_scale(TextSize::Sm)
            .text_color(colours::FG_MUTED.hsla())
            .child(
                form_checkbox(
                    "docker-show-stopped",
                    t(cx, docker::PANEL_SHOW_STOPPED_LABEL, &[]),
                )
                .checked(show_stopped)
                .on_change(move |on, _, cx| {
                    store.update(cx, |s, cx| s.set_show_stopped(on, cx));
                }),
            )
            .child(div().flex_1())
            .child(mark("docker-summary", div().child(text(summary))))
            .into_any_element()
    }

    fn containers(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let query = self.query(cx);
        let docker_store = self.store.read(cx);
        let all = docker_store.containers(cx);
        let filter = ContainerFilter {
            query: &query,
            show_stopped: docker_store.show_stopped,
            collapsed: &docker_store.collapsed,
        };
        let built = container_rows(all, &filter);
        let keys: Rc<Vec<String>> = Rc::new(built.iter().map(ContainerRow::key).collect());
        let rows: Vec<Row> = built.into_iter().map(Row::from).collect();
        if rows.is_empty() {
            let (title, hint) = container_empty(!all.is_empty(), &filter);
            return list_empty("vm", t(cx, title, &[]), Some(t(cx, hint, &[])));
        }
        let selected = docker_store
            .selection
            .as_ref()
            .filter(|s| s.kind == Kind::Container)
            .map(|s| s.id.clone());
        let busy = docker_store.busy.clone();
        let rows: Rc<Vec<Row>> = Rc::new(rows);
        let list_rows: Vec<ListRow> = rows
            .iter()
            .zip(keys.iter())
            .map(|(row, key)| {
                let mut out = ListRow::new(key.clone(), "docker-row");
                match row {
                    Row::Group { open, .. } => {
                        out.has_children = true;
                        out.expanded = *open;
                    }
                    Row::Container { grouped, .. } => {
                        out.depth = usize::from(*grouped);
                    }
                }
                out
            })
            .collect();
        let store = self.store.clone();
        let focus = self.focus[0].clone();
        let handle = self.lists[0].clone();
        let render = {
            let (rows, store, focus, handle) =
                (rows.clone(), store.clone(), focus.clone(), handle.clone());
            move |at: RowCtx, window: &mut Window, cx: &mut App| {
                let row = &rows[at.index];
                let key = &keys[at.index];
                let row_focus = focus.claim(key, at.active, &handle, window, cx);
                match row {
                    Row::Group {
                        project,
                        members,
                        open,
                    } => {
                        let members: Vec<&Container> = members.iter().collect();
                        group_row(project, &members, *open, &row_focus, &store, cx)
                    }
                    Row::Container { container, grouped } => container_row(
                        container,
                        *grouped,
                        selected.as_deref() == Some(container.id.as_str()),
                        RowCtl {
                            busy: busy.contains(&container.id),
                            focus: &row_focus,
                            store: &store,
                        },
                        cx,
                    ),
                }
            }
        };
        let select = {
            let (rows, store) = (rows.clone(), store.clone());
            move |index: usize, _: &mut Window, cx: &mut App| match rows.get(index) {
                Some(Row::Container { container, .. }) => store.update(cx, |s, cx| {
                    s.open_container(&container.id, DetailTab::Overview, cx)
                }),
                Some(Row::Group { project, .. }) => {
                    store.update(cx, |s, cx| s.toggle_group(project, cx))
                }
                None => {}
            }
        };
        // Enter and a double click open the logs; on a group only Enter opens or closes it.
        let open = {
            let (rows, store, focus) = (rows.clone(), store.clone(), focus.clone());
            move |index: usize, _: &mut Window, cx: &mut App| match rows.get(index) {
                Some(Row::Container { container, .. }) => store.update(cx, |s, cx| {
                    s.open_container(&container.id, DetailTab::Logs, cx)
                }),
                Some(Row::Group { project, .. }) if focus.entered() => {
                    store.update(cx, |s, cx| s.toggle_group(project, cx));
                }
                _ => {}
            }
        };
        let toggle = {
            let (rows, store) = (rows.clone(), store.clone());
            move |index: usize, expand: bool, _: &mut Window, cx: &mut App| {
                if let Some(Row::Group { project, open, .. }) = rows.get(index)
                    && *open != expand
                {
                    store.update(cx, |s, cx| s.toggle_group(project, cx));
                }
            }
        };
        let menu = {
            let (rows, store) = (rows.clone(), store.clone());
            move |index: usize, at: Point<Pixels>, window: &mut Window, cx: &mut App| {
                if let Some(Row::Container { container, .. }) = rows.get(index) {
                    store.update(cx, |s, cx| {
                        s.open_container(&container.id, DetailTab::Overview, cx)
                    });
                    let items = container_menu(container, &store, cx);
                    open_menu(window, at, items, cx);
                }
            }
        };
        // A compose group is one line, a container two.
        let (single, double) = (tree_panel::row_height(cx), row_height(cx));
        let heights = rows
            .iter()
            .map(|row| match row {
                Row::Group { .. } => single,
                Row::Container { .. } => double,
            })
            .collect();
        let list = virtual_list("docker-container-list", list_rows, double, render)
            .row_heights(heights)
            .handle(&handle)
            .on_active_change(focus.follow())
            .on_select(select)
            .on_move(|_, _, _| {})
            .on_open(open)
            .on_toggle(toggle)
            .on_menu(menu)
            .into_any_element();
        focus.watch(list)
    }

    /// One of the image, volume and network lists: an icon, then the cells of each row.
    fn resources(
        &self,
        testid: &'static str,
        kind: Kind,
        glyph: &'static str,
        empty: (String, Option<String>),
        rows: Vec<Resource>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if rows.is_empty() {
            return list_empty(glyph, empty.0, empty.1);
        }
        let selected = self
            .store
            .read(cx)
            .selection
            .as_ref()
            .filter(|s| s.kind == kind)
            .map(|s| s.id.clone());
        let slot = match kind {
            Kind::Volume => 2,
            Kind::Network => 3,
            _ => 1,
        };
        let (focus, handle) = (self.focus[slot].clone(), self.lists[slot].clone());
        let rows = Rc::new(rows);
        let list_rows: Vec<ListRow> = rows
            .iter()
            .map(|r| ListRow::new(r.id.clone(), "docker-row"))
            .collect();
        let render = {
            let (rows, focus, handle) = (rows.clone(), focus.clone(), handle.clone());
            move |at: RowCtx, window: &mut Window, cx: &mut App| {
                let row = &rows[at.index];
                let row_focus = focus.claim(&row.id, at.active, &handle, window, cx);
                let on = selected.as_deref() == Some(row.id.as_str());
                let body = div()
                    .id(SharedString::from(row.id.clone()))
                    .track_focus(&row_focus)
                    .size_full()
                    .flex()
                    .items_center()
                    .gap(px(lengths::S_3))
                    .px(px(lengths::S_3))
                    .when(on, |el| el.bg(colours::SELECT.hsla()))
                    .child(
                        div()
                            .flex_none()
                            .text_color(colours::FG_MUTED.hsla())
                            .child(icon(glyph).size(13.0)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .gap(px(lengths::S_2))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncated(Truncate::End)
                                    .child(text(row.title.clone())),
                            )
                            .when_some(row.note.clone(), |el, note| el.child(muted(note))),
                    )
                    .child(
                        muted(row.used.clone().unwrap_or_default())
                            .flex_none()
                            .w(px(RESOURCE_USED_W))
                            .text_center(),
                    )
                    .child(
                        muted(row.tail.clone())
                            .flex_none()
                            .w(px(RESOURCE_TAIL_W))
                            .truncated(Truncate::End)
                            .text_right()
                            .when(row.tail_data, |el| el.font_family(DATA_FONT)),
                    );
                mark("docker-row", body.aria_selected(on))
                    .focus(&row_focus)
                    .data("id", row.id.clone())
                    .selected(on)
                    .role(gpui::Role::ListBoxOption, row.title.clone())
                    .into_any_element()
            }
        };
        let store = self.store.clone();
        let select = {
            let rows = rows.clone();
            move |index: usize, cx: &mut App| {
                if let Some(row) = rows.get(index) {
                    let selection = Selection {
                        kind,
                        id: row.id.clone(),
                    };
                    store.update(cx, |s, cx| {
                        s.select(Some(selection), DetailTab::Overview, cx)
                    });
                }
            }
        };
        let list = virtual_list(testid, list_rows, tree_panel::row_height(cx), render)
            .handle(&handle)
            .on_active_change(focus.follow())
            .on_select(move |i, _, cx| select(i, cx))
            .on_move(|_, _, _| {})
            .into_any_element();
        focus.watch(list)
    }

    fn list(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let section = self.store.read(cx).section;
        let query = self.query(cx);
        let docker_store = self.store.read(cx);
        match docker_store.load(section, cx) {
            Load::Ready => {}
            Load::Loading => return list_loading(cx),
            Load::Failed(error, retry) => return list_failed(error, retry, cx),
        }
        match section {
            Section::Containers => self.containers(cx),
            Section::Images => {
                let rows = image_rows(docker_store.images(cx), &query)
                    .into_iter()
                    .map(|r| image_resource(&r))
                    .collect();
                let (title, hint) = image_empty(&query);
                let empty = (t(cx, title, &[]), hint.map(|h| t(cx, h, &[])));
                self.resources("docker-image-list", Kind::Image, "package", empty, rows, cx)
            }
            Section::Volumes => {
                let rows = volume_rows(docker_store.volumes(cx), &query)
                    .into_iter()
                    .map(volume_resource)
                    .collect();
                let (title, hint) = volume_empty(&query);
                let empty = (t(cx, title, &[]), hint.map(|h| t(cx, h, &[])));
                self.resources(
                    "docker-volume-list",
                    Kind::Volume,
                    "database",
                    empty,
                    rows,
                    cx,
                )
            }
            Section::Networks => {
                let rows = network_rows(docker_store.networks(cx), &query)
                    .into_iter()
                    .map(network_resource)
                    .collect();
                let (title, hint) = network_empty(&query);
                let empty = (t(cx, title, &[]), hint.map(|h| t(cx, h, &[])));
                self.resources(
                    "docker-network-list",
                    Kind::Network,
                    "globe",
                    empty,
                    rows,
                    cx,
                )
            }
        }
    }
}

/// A [`ContainerRow`] that owns its records, for the row closures of the list.
enum Row {
    Group {
        project: String,
        members: Vec<Container>,
        open: bool,
    },
    Container {
        container: Box<Container>,
        grouped: bool,
    },
}

impl From<ContainerRow<'_>> for Row {
    fn from(row: ContainerRow<'_>) -> Self {
        match row {
            ContainerRow::Group {
                project,
                members,
                open,
            } => Self::Group {
                project: project.to_string(),
                members: members.into_iter().cloned().collect(),
                open,
            },
            ContainerRow::Container { container, grouped } => Self::Container {
                container: Box::new(container.clone()),
                grouped,
            },
        }
    }
}

struct Resource {
    id: String,
    title: String,
    /// What the web draws muted after the title.
    note: Option<String>,
    used: Option<String>,
    tail: String,
    /// Whether the tail reads in the data font.
    tail_data: bool,
}

/// How many containers use a resource; nothing when none do.
fn used(count: i64) -> Option<String> {
    (count > 0).then(|| count.to_string())
}

fn image_resource(row: &ImageRow) -> Resource {
    let image: &Image = row.image;
    let note: Vec<String> = [
        (row.more_tags() > 0).then(|| format!("+{}", row.more_tags())),
        image.dangling.then(|| short_id(&image.id).to_owned()),
    ]
    .into_iter()
    .flatten()
    .collect();
    Resource {
        id: image.id.clone(),
        title: row.title.to_string(),
        note: (!note.is_empty()).then(|| note.join(" ")),
        used: used(image.containers),
        tail: kira_i18n::format::bytes(image.size as f64),
        tail_data: true,
    }
}

fn volume_resource(volume: &Volume) -> Resource {
    let count = i64::try_from(volume.used_by.len()).unwrap_or(i64::MAX);
    Resource {
        id: volume.name.clone(),
        title: volume.name.clone(),
        note: None,
        used: used(count),
        tail: volume.driver.clone(),
        tail_data: false,
    }
}

fn network_resource(network: &Network) -> Resource {
    Resource {
        id: network.id.clone(),
        title: network.name.clone(),
        note: None,
        used: used(network.containers),
        tail: network.driver.clone(),
        tail_data: false,
    }
}

fn list_loading(cx: &App) -> AnyElement {
    let state = empty_state(t(cx, common::STATE_LOADING_LOADING, &[]))
        .loading(true)
        .fill(true)
        .testid("query-loading");
    div().size_full().child(state).into_any_element()
}

fn list_failed(error: String, retryable: bool, cx: &App) -> AnyElement {
    let mut state = empty_state(t(cx, common::STATE_LOAD_FAILED_TITLE, &[]))
        .icon("warning")
        .description(error)
        .fill(true);
    if retryable {
        let retry = action_button("query-retry")
            .icon("refresh")
            .label(t(cx, common::ACTION_RETRY_LABEL, &[]))
            .variant(ButtonVariant::Toolbar)
            .on_press(|_, cx| Docker::reread(cx));
        state = state.child(retry);
    }
    mark("query-error", div().size_full().child(state)).into_any_element()
}

fn list_empty(glyph: &'static str, title: String, hint: Option<String>) -> AnyElement {
    let mut state = empty_state(title).icon(glyph).fill(true);
    if let Some(hint) = hint {
        state = state.description(hint);
    }
    mark("docker-list-empty", div().size_full().child(state)).into_any_element()
}

fn group_row(
    project: &str,
    members: &[&Container],
    open: bool,
    focus: &gpui::FocusHandle,
    store: &Entity<Docker>,
    cx: &mut App,
) -> AnyElement {
    let running = members.iter().filter(|c| c.state == "running").count();
    let name = project.to_owned();
    let action = |testid: &'static str,
                  glyph: &'static str,
                  tone: Tone,
                  label: String,
                  group: GroupAction| {
        let targets: Vec<String> = group
            .targets(members)
            .into_iter()
            .map(|c| c.id.clone())
            .collect();
        let store = store.clone();
        icon_button(testid, glyph, label)
            .variant(ButtonVariant::Toolbar)
            .tone(tone)
            .on_press(move |_, cx| {
                cx.stop_propagation();
                let action = match group {
                    GroupAction::Start => Action::Start,
                    GroupAction::Stop => Action::Stop,
                };
                store.update(cx, |s, cx| s.act(action, targets.clone(), cx));
            })
    };
    let toggle = {
        let (store, name) = (store.clone(), name.clone());
        action_button("docker-group-toggle")
            .icon(if open {
                "chevron-down"
            } else {
                "chevron-right"
            })
            .name(name.clone())
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::KiraIcon)
            .on_press(move |_, cx| {
                cx.stop_propagation();
                store.update(cx, |s, cx| s.toggle_group(&name, cx));
            })
    };
    let sample = members.first();
    let mut actions = div().flex().items_center();
    for (testid, glyph, tone, label, group) in [
        (
            "docker-group-start",
            "play",
            Tone::Ok,
            common::ACTION_START_ALL_LABEL,
            GroupAction::Start,
        ),
        (
            "docker-group-stop",
            "debug-stop",
            Tone::Error,
            common::ACTION_STOP_ALL_LABEL,
            GroupAction::Stop,
        ),
    ] {
        actions = actions.child(action(testid, glyph, tone, t(cx, label, &[]), group));
    }
    let body = row_body(group_key(project), focus)
        .group(ROW_GROUP)
        .gap(px(lengths::S_2))
        .px(px(lengths::S_3))
        .child(div().w(px(TWISTY_W)).flex().justify_center().child(toggle))
        .when_some(sample, |el, container| {
            let mut compose = (*container).clone();
            compose.origin = "compose".to_owned();
            el.child(origin_icon("docker-group-icon", &compose, cx))
        })
        .child(
            div()
                .flex_1()
                .truncated(Truncate::End)
                .font_weight(gpui::FontWeight::MEDIUM)
                .child(text(name.clone())),
        )
        .child(
            div()
                .text_scale(TextSize::Sm)
                .text_color(colours::FG_MUTED.hsla())
                .child(text(format!("{running}/{}", members.len()))),
        )
        .child(revealed(actions, ROW_GROUP));
    mark("docker-group", body)
        .focus(focus)
        .data("project", name)
        .into_any_element()
}

fn container_row(
    container: &Container,
    grouped: bool,
    selected: bool,
    ctl: RowCtl,
    cx: &mut App,
) -> AnyElement {
    let RowCtl { busy, focus, store } = ctl;
    let running = container.state == "running";
    let act = |action: Action| {
        let (store, id) = (store.clone(), container.id.clone());
        move |_: &mut Window, cx: &mut App| {
            cx.stop_propagation();
            store.update(cx, |s, cx| s.act(action, vec![id.clone()], cx));
        }
    };
    let trailing = if busy {
        spinner(13.0, kira_ui::controls::SpinnerIcon::Loading, None).into_any_element()
    } else if running {
        icon_button(
            "docker-row-stop",
            "debug-stop",
            action_label(Action::Stop, cx),
        )
        .variant(ButtonVariant::Toolbar)
        .tone(Tone::Error)
        .on_press(act(Action::Stop))
        .into_any_element()
    } else {
        icon_button("docker-row-start", "play", action_label(Action::Start, cx))
            .variant(ButtonVariant::Toolbar)
            .tone(Tone::Ok)
            .on_press(act(Action::Start))
            .into_any_element()
    };
    let ports = port_label(container);
    let name = div()
        .flex()
        .items_center()
        .gap(px(lengths::S_2))
        .min_w_0()
        .child(mark(
            "docker-row-name",
            div()
                .flex_1()
                .truncated(Truncate::End)
                .when(!running, |el| el.text_color(colours::FG_MUTED.hsla()))
                .child(text(container.name.clone())),
        ))
        .when(shows_origin(container, grouped), |el| {
            el.child(origin_icon("docker-origin-icon", container, cx))
        })
        .when(!running, |el| {
            el.child(mark(
                "docker-row-state",
                div()
                    .text_scale(TextSize::Sm)
                    .text_color(colours::FG_MUTED.hsla())
                    .child(text(container.state.clone())),
            ))
        });
    let meta = div()
        .flex()
        .gap(px(lengths::S_2))
        .min_w_0()
        .text_scale(TextSize::Sm)
        .text_color(colours::FG_MUTED.hsla())
        .child(mark(
            "docker-row-image",
            div()
                .flex_1()
                .truncated(Truncate::End)
                .child(text(container.image.clone())),
        ))
        .when(!ports.is_empty(), |el| {
            el.child(mark(
                "docker-row-ports",
                div().flex_none().child(text(ports)),
            ))
        });
    let body = row_body(container.id.clone(), focus)
        .group(ROW_GROUP)
        .gap(px(lengths::S_2))
        .pl(px(lengths::S_3 + if grouped { INDENT } else { 0.0 }))
        .pr(px(lengths::S_3))
        .when(selected, |el| el.bg(colours::SELECT.hsla()))
        .aria_selected(selected)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(lengths::S_3))
                        .child(mark(
                            "docker-state-dot",
                            div().flex_none().child(status_dot(
                                state_tone(&container.state),
                                false,
                                None,
                            )),
                        ))
                        .child(name.flex_1()),
                )
                .child(meta.pl(px(lengths::S_4 + lengths::S_3))),
        )
        .child(if busy {
            trailing
        } else {
            revealed(div().flex_none(), ROW_GROUP)
                .child(trailing)
                .into_any_element()
        });
    mark("docker-row", body)
        .focus(focus)
        .data("id", container.id.clone())
        .data("name", container.name.clone())
        .data("container-state", container.state.clone())
        .selected(selected)
        .role(gpui::Role::ListBoxOption, container.name.clone())
        .into_any_element()
}

fn container_menu(container: &Container, store: &Entity<Docker>, cx: &App) -> Vec<MenuItem> {
    let running = container.state == "running";
    let entry = |id: &'static str, label: String, glyph: &'static str, disabled: bool| Entry {
        id: id.into(),
        label: label.into(),
        icon: Some(glyph.into()),
        disabled,
        ..Entry::default()
    };
    let act = |action: Action| {
        let (store, id) = (store.clone(), container.id.clone());
        move |cx: &mut App| store.update(cx, |s, cx| s.act(action, vec![id.clone()], cx))
    };
    let copy = |value: String| {
        move |cx: &mut App| cx.write_to_clipboard(ClipboardItem::new_string(value.clone()))
    };
    let logs = {
        let (store, id) = (store.clone(), container.id.clone());
        move |cx: &mut App| store.update(cx, |s, cx| s.open_container(&id, DetailTab::Logs, cx))
    };
    let start = entry("start", action_label(Action::Start, cx), "play", running);
    let stop = entry(
        "stop",
        action_label(Action::Stop, cx),
        "debug-stop",
        !is_active(&container.state),
    );
    let restart = entry(
        "restart",
        action_label(Action::Restart, cx),
        "debug-restart",
        !running,
    );
    let logs_entry = entry("logs", t(cx, common::TAB_LOGS_LABEL, &[]), "output", false);
    let terminal = {
        let (store, id) = (store.clone(), container.id.clone());
        move |cx: &mut App| {
            store.update(cx, |s, cx| s.open_container(&id, DetailTab::Terminal, cx));
        }
    };
    let terminal_entry = entry(
        "terminal",
        t(cx, common::ACTION_OPEN_TERMINAL_LABEL, &[]),
        "terminal",
        !running,
    );
    let copy_id = entry(
        "copy-id",
        t(cx, common::ACTION_COPY_ID_LABEL, &[]),
        "copy",
        false,
    );
    let copy_name = entry(
        "copy-name",
        t(cx, common::ACTION_COPY_NAME_LABEL, &[]),
        "copy",
        false,
    );
    vec![
        MenuItem::item(start, act(Action::Start)),
        MenuItem::Item {
            entry: stop,
            danger: true,
            shortcut: None,
            run: Rc::new(act(Action::Stop)),
        },
        MenuItem::item(restart, act(Action::Restart)),
        MenuItem::Separator,
        MenuItem::item(logs_entry, logs),
        MenuItem::item(terminal_entry, terminal),
        MenuItem::Separator,
        MenuItem::item(copy_id, copy(container.id.clone())),
        MenuItem::item(copy_name, copy(container.name.clone())),
    ]
}

impl Render for DockerPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let docker_store = self.store.read(cx);
        let ready = docker_store.ready(cx);
        let selected = docker_store.selection.is_some();
        let section = docker_store.section;
        let mut frame = panel("docker-panel", t(cx, common::PRODUCT_DOCKER_LABEL, &[]))
            .title_item(endpoint_chip(&self.store, cx));
        for action in self.toolbar(ready, selected, cx) {
            frame = frame.action(action);
        }
        let mut body = div().size_full().flex().flex_col().min_h_0();
        if ready {
            if self.show_search {
                body = body.child(div().px(px(lengths::S_3)).py(px(lengths::S_2)).child(
                    search_field(
                        "tree-search",
                        &self.search,
                        t(cx, common::ACTION_SEARCH_LABEL, &[]),
                        t(cx, common::ACTION_CLEAR_SEARCH_LABEL, &[]),
                    ),
                ));
            }
            if let Some(offer) = self.store.read(cx).restore_offer(cx) {
                body = body.child(restore_banner(&self.store, offer, cx));
            }
            // A long language makes the switch wider than the panel: it scrolls sideways.
            let switch = div()
                .id("docker-sections")
                .overflow_x_scroll()
                .track_scroll(&self.switch_scroll)
                .px(px(lengths::S_3))
                .py(px(lengths::S_2))
                .flex()
                .child(div().flex_none().child(self.sections(cx)));
            body = body.child(mark("docker-sections", switch).scroll(&self.switch_scroll));
            if section == Section::Containers {
                body = body.child(self.summary(cx));
            }
            let list = self.list(cx);
            body = body.child(div().flex_1().min_h_0().child(list));
        } else {
            body = body.child(connection_state(&self.store, cx));
        }
        panel_search(div().size_full(), cx).child(frame.body(body))
    }
}
