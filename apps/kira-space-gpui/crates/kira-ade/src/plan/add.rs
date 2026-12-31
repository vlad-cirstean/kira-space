//! The Add popover (a new task, or an existing branch) and a card's own add menu.

use kira_core::hosts::host_label;
use kira_core::view::toasts::toast_error;
use kira_ui::column;
use kira_ui::controls::icon_button;
use kira_ui::controls::{clipped, error_alert, subtle};
use kira_ui::scale::{ADD_POPOVER_W, Extent, Space};
use kira_ui::style::KiraStyle as _;
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, AppContext as _, Bounds, Context, Div, Entity, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, Point, SharedString, Styled as _, Subscription,
    Window, div,
};
use gpui_component::IndexPath;
use gpui_component::input::{InputEvent, InputState};
use gpui_component::select::{SelectEvent, SelectState};
use kira_core::clock::Clock;
use kira_core::dialogs::confirm::Tone as SubmitTone;
use kira_core::prompts::picker_recents::PickerRecents;
use kira_core::text::t;
use kira_core::view::dialog_host::primary_button;
use kira_editor::{Editor, EditorEvent, EditorLanguage, EditorOptions};
use kira_i18n::format;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, space};
use kira_i18n::{Arg, Translator};
use kira_query::error::error_text;
use kira_query::{
    client::{self, Keep},
    key::{Key, Prefix},
    query::Query,
};
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button};
use kira_ui::forms::{Listed, Orientation, Pick, SelectSize, field, form_input, form_select};
use kira_ui::mark;
use kira_ui::overlay::float::Draft as Dismiss;
use kira_ui::overlay::popover::point_popover;
use kira_ui::panel::{TabSpec, tabs};
use kira_ui::picker::{
    ComboboxLabels, PickerGroup, PickerOption, ProjectItem, combobox, project_options,
    project_picker,
};
use kira_ui::timer::Debounce;
use kira_wire::adewire::{
    AddExistingBranchArgs, AddTaskRepoArgs, CandidateBranchesArgs, CandidateBranchesResult,
    CreateTaskArgs, LinkReading, LinkTextArgs, Repo,
};
use kira_wire::bridge::{self, HostView};

use super::PlanView;
use super::add_link::LinkSearch;
use super::model::{Card, repo_label};
use crate::ops::OpKind;

/// How long typing rests before a pasted link is read.
const SETTLE: Duration = Duration::from_millis(150);

const RECENT: &str = "ade.branch";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum AddTab {
    New,
    Branch,
}

impl AddTab {
    fn testid(self) -> &'static str {
        match self {
            Self::New => "ade-add-tab-new",
            Self::Branch => "ade-add-tab-branch",
        }
    }

    fn label(self) -> Message {
        match self {
            Self::New => space::ADE_BOARD_NEW_TASK_LABEL,
            Self::Branch => space::ADE_ADD_TAB_BRANCH_LABEL,
        }
    }
}

/// The candidate list as the picker takes it, rebuilt only when the answer changes.
#[derive(Default)]
pub(super) struct Candidates {
    seen: Vec<(String, String)>,
    pub(super) options: Rc<Vec<PickerOption>>,
    groups: Vec<PickerGroup>,
    /// Option value to repo and branch name.
    pub(super) picks: Vec<(SharedString, String, String)>,
}

/// What a closed Add popover held.
#[derive(Clone, Default)]
pub(super) struct Draft {
    title: String,
    link: String,
    notes: String,
}

pub(super) struct AddForm {
    at: Point<Pixels>,
    tab: AddTab,
    /// The task a picked branch joins, with its title.
    pub(super) attach: Option<(String, String)>,
    title: Entity<InputState>,
    link: Entity<InputState>,
    notes: Entity<Editor>,
    host: String,
    host_select: Entity<SelectState<Vec<Pick>>>,
    host_picks: Vec<Pick>,
    hosts: Option<(Query<Vec<HostView>>, Subscription)>,
    reading: Option<(String, Query<LinkReading>, Subscription)>,
    settle: Debounce<PlanView>,
    pub(super) search: LinkSearch,
    listing: Option<(Query<CandidateBranchesResult>, Subscription)>,
    candidates: Candidates,
    _subscriptions: Vec<Subscription>,
}

/// A query of `method`, with the subscription that redraws the view on its changes.
macro_rules! watched {
    ($method:expr, $args:expr, $cx:expr) => {
        Key::new($method, $args).ok().map(|key| {
            let query = Query::new(&key, Keep::Idle, $cx);
            let subscription = query.observe($cx);
            (query, subscription)
        })
    };
}
pub(crate) use watched;

/// The menu under a card's add button.
pub(super) struct CardAdd {
    pub(super) task_id: String,
    button: Bounds<Pixels>,
}

impl PlanView {
    pub(super) fn open_add(
        &mut self,
        at: Point<Pixels>,
        attach: Option<(String, String)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let hint = |message, cx: &Context<Self>| t(cx, message, &[]);
        let title_hint = hint(space::ADE_ADD_TITLE_PLACEHOLDER, cx);
        let link_hint = hint(space::ADE_ADD_LINK_PLACEHOLDER, cx);
        let draft = attach.is_none().then(|| self.add_draft.clone()).flatten();
        let draft = draft.unwrap_or_default();
        let title = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(title_hint)
                .default_value(draft.title)
        });
        let link = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(link_hint)
                .default_value(draft.link)
        });
        let options = EditorOptions {
            language: EditorLanguage::Markdown,
            label: t(cx, space::COMMON_NOTES_LABEL, &[]).into(),
            wrap: kira_editor::Wrap::On,
            ..EditorOptions::default()
        };
        let notes = Editor::new(options, &draft.notes, window, cx);
        let host_select = cx.new(|cx| SelectState::new(Vec::<Pick>::new(), None, window, cx));
        let subscriptions = vec![
            cx.subscribe(
                &host_select,
                |this, _, event: &SelectEvent<Vec<Pick>>, cx| {
                    let SelectEvent::Confirm(value) = event;
                    if let (Some(add), Some(value)) = (&mut this.add, value) {
                        add.host = value.to_string();
                        cx.notify();
                    }
                },
            ),
            cx.subscribe(&notes, |_, _, event: &EditorEvent, cx| {
                if matches!(event, EditorEvent::Changed) {
                    cx.notify();
                }
            }),
            cx.subscribe_in(&title, window, |this, _, event, _, cx| match event {
                InputEvent::PressEnter { .. } => this.create_from_form(cx),
                InputEvent::Change => cx.notify(),
                _ => {}
            }),
            cx.subscribe_in(&link, window, |this, _, event, _, cx| match event {
                InputEvent::PressEnter { .. } => this.create_from_form(cx),
                InputEvent::Change => this.settle_link(cx),
                _ => {}
            }),
        ];
        let tab = if attach.is_some() {
            AddTab::Branch
        } else {
            // The popover takes the focus as it opens, so the title asks after that.
            let title = title.clone();
            window.on_next_frame(move |window, _| {
                window.on_next_frame(move |window, cx| {
                    title.update(cx, |title, cx| title.focus(window, cx));
                });
            });
            AddTab::New
        };
        let hosts = watched!(bridge::HOSTS_SERVICE_LIST, &[], cx);
        self.adding.reset();
        self.add = Some(Box::new(AddForm {
            at,
            tab,
            attach,
            title,
            link,
            notes,
            host: String::new(),
            host_select,
            host_picks: Vec::new(),
            hosts,
            reading: None,
            settle: Debounce::new(SETTLE),
            search: LinkSearch::new(SETTLE),
            listing: None,
            candidates: Candidates::default(),
            _subscriptions: subscriptions,
        }));
        if tab == AddTab::Branch {
            self.list_candidates(cx);
        }
        cx.notify();
    }

    /// Closes the popover; a new task's typed fields wait for the next opening.
    pub(super) fn close_add(&mut self, cx: &mut Context<Self>) {
        if let Some(add) = self.add.take()
            && add.attach.is_none()
        {
            self.add_draft = Some(Draft {
                title: add.title.read(cx).value().to_string(),
                link: add.link.read(cx).value().to_string(),
                notes: add.notes.read(cx).text(cx).to_string(),
            });
        }
        cx.notify();
    }

    fn list_candidates(&mut self, cx: &mut Context<Self>) {
        // Branches move under git's feet, so every showing reads them again.
        client::invalidate(
            &Prefix::method(bridge::ADE_TASK_SERVICE_CANDIDATE_BRANCHES),
            cx,
        );
        let args = CandidateBranchesArgs {
            code_repo_id: String::new(),
        };
        let listing = watched!(bridge::ADE_TASK_SERVICE_CANDIDATE_BRANCHES, &(args,), cx);
        if let Some(add) = &mut self.add {
            add.listing = listing;
        }
    }

    fn settle_link(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        let Some(add) = &mut self.add else {
            return;
        };
        add.settle.call(cx, |this, cx| {
            let Some(add) = &mut this.add else {
                return;
            };
            let typed = add.link.read(cx).value().trim().to_string();
            if typed.is_empty() {
                return;
            }
            let args = LinkTextArgs {
                text: typed.clone(),
            };
            let reading = watched!(bridge::ADE_TASK_SERVICE_READ_LINK_TEXT, &(args,), cx);
            add.reading = reading.map(|(query, subscription)| (typed, query, subscription));
            cx.notify();
        });
    }

    /// What the settled link field holds, in the backend's words.
    fn link_reading(&self, add: &AddForm, cx: &Context<Self>) -> Option<String> {
        let (text_read, query, _) = add.reading.as_ref()?;
        if add.link.read(cx).value().trim() != text_read {
            return None;
        }
        let reading = query.state(cx).data?;
        Some(if reading.kind.is_empty() || reading.kind == "branch" {
            t(cx, space::ADE_ADD_LINK_NOT_TRACKER_HINT, &[])
        } else {
            reading.label.clone()
        })
    }

    fn cant_create(&self, add: &AddForm, cx: &Context<Self>) -> bool {
        (add.title.read(cx).value().trim().is_empty()
            && add.link.read(cx).value().trim().is_empty())
            || self.adding.pending()
    }

    fn create_from_form(&mut self, cx: &mut Context<Self>) {
        let Some(add) = &self.add else {
            return;
        };
        if self.cant_create(add, cx) {
            return;
        }
        let title = add.title.read(cx).value().trim().to_string();
        let link = add.link.read(cx).value().trim().to_string();
        self.create_task(title, link, cx);
    }

    /// A new task on the Plan's next work day, with the form's notes and host.
    pub(super) fn create_task(&mut self, title: String, link: String, cx: &mut Context<Self>) {
        let (Some(add), Some(model)) = (&self.add, self.model(cx)) else {
            return;
        };
        let args = CreateTaskArgs {
            title,
            link_text: link,
            notes: add.notes.read(cx).text(cx).to_string(),
            day: Some(model.add_day),
            host_id: add.host.clone(),
            ..CreateTaskArgs::default()
        };
        let window = self.window.window_id();
        self.adding.run(
            cx,
            |this: &mut Self| &mut this.adding,
            move |cx| {
                let call = client::call(bridge::ADE_TASK_SERVICE_CREATE_TASK, (args,), cx);
                let view = cx.weak_entity();
                let cx = cx.to_async();
                async move {
                    let made = call.await;
                    if let Err(error) = &made {
                        // The popover shows it; closed, only a toast can.
                        let message = error_text(error);
                        cx.update(|cx| {
                            view.update(cx, |this, cx| {
                                if this.add.is_none() {
                                    toast_error(window, message, cx);
                                }
                            })
                        })
                        .ok();
                    }
                    made
                }
            },
            |task, this, cx| this.made(task.id, cx),
        );
    }

    /// A task was made: select it and drop the form and its draft.
    pub(super) fn made(&mut self, task_id: String, cx: &mut Context<Self>) {
        self.selected = Some(task_id);
        self.add = None;
        self.add_draft = None;
        cx.notify();
    }

    /// Adds the picked branch behind a chip on its task, or a toast on failure.
    fn attach_branch(&mut self, value: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(add) = &self.add else {
            return;
        };
        let Some((_, repo, name)) = add.candidates.picks.iter().find(|p| p.0.as_ref() == value)
        else {
            return;
        };
        let task_id = add
            .attach
            .as_ref()
            .map_or_else(String::new, |a| a.0.clone());
        let args = AddExistingBranchArgs {
            code_repo_id: repo.clone(),
            name: name.clone(),
            task_id: task_id.clone(),
        };
        let target = format!("{repo}:{name}");
        PickerRecents::load(cx).note(RECENT, &target, cx);
        self.close_add(cx);
        let view = cx.entity().downgrade();
        self.run_op(
            OpKind::AttachBranch,
            task_id,
            &target,
            window.window_handle().window_id(),
            move |cx| {
                let call = client::call(bridge::ADE_TASK_SERVICE_ADD_EXISTING_BRANCH, (args,), cx);
                cx.spawn(async move |_, cx| {
                    let added = call
                        .await
                        .map_err(|error| kira_query::error::error_text(&error))?;
                    view.update(cx, |this, cx| {
                        this.selected = Some(added.task.id);
                        cx.notify();
                    })
                    .ok();
                    Ok(())
                })
            },
            cx,
        );
    }

    /// Rebuilds the options when the listing changed.
    fn sync_candidates(&mut self, cx: &mut Context<Self>) {
        let repos = self.repos(cx);
        let Some(add) = &mut self.add else {
            return;
        };
        let Some(data) = add.listing.as_ref().and_then(|l| l.0.state(cx).data) else {
            return;
        };
        if seen_of(data) == add.candidates.seen {
            return;
        }
        add.candidates = candidate_options(data, &repos, cx);
    }

    fn branch_tab(&mut self, cx: &mut Context<Self>) -> AnyElement {
        self.sync_candidates(cx);
        let (link, hides_list) = self.link_block(cx);
        let Some(add) = &self.add else {
            return div().into_any_element();
        };
        let state = add.listing.as_ref().map(|l| l.0.state(cx));
        let loading = state.as_ref().is_none_or(|s| s.loading);
        let error = state
            .as_ref()
            .and_then(|s| s.error)
            .map(kira_query::error::error_text);
        let recents = PickerRecents::load(cx);
        let recent: Vec<SharedString> = recents
            .recent(RECENT)
            .iter()
            .filter_map(|target| {
                add.candidates
                    .picks
                    .iter()
                    .find(|p| format!("{}:{}", p.1, p.2) == *target)
                    .map(|p| p.0.clone())
            })
            .collect();
        let view = cx.entity();
        let (close, search) = (view.clone(), view.clone());
        let options = if hides_list {
            Rc::default()
        } else {
            add.candidates.options.clone()
        };
        let empty = if hides_list {
            String::new()
        } else {
            t(cx, common::PICKER_NO_BRANCHES_EMPTY, &[])
        };
        let mut picker = combobox("ade-branch", options, combobox_labels(cx))
            .placeholder(t(cx, space::ADE_ADD_SEARCH_BRANCHES_PLACEHOLDER, &[]))
            .groups(add.candidates.groups.clone())
            .recent(recent)
            .empty(empty)
            .on_query(move |typed, _, cx| {
                search.update(cx, |this, cx| this.search_link(typed, cx));
            })
            .on_select(move |value, window, cx| {
                view.update(cx, |this, cx| this.attach_branch(value, window, cx));
            })
            .on_close(move |_, cx| close.update(cx, |this, cx| this.close_add(cx)));
        if let Some(link) = link {
            picker = picker.top(link);
        }
        if loading {
            picker = picker.loading(t(cx, space::ADE_ADD_LINK_PENDING_LABEL, &[]));
        }
        if let Some(error) = error {
            picker = picker.error(error);
        }
        let attach = add.attach.as_ref().map(|(_, title)| {
            let line = t(
                cx,
                space::ADE_ADD_ATTACH_LABEL,
                &[("title", Arg::Text(title.clone()))],
            );
            mark("ade-add-attach", clipped(line).pad_x(Space::S4))
        });
        let entry = self.intake_link(cx);
        let view = cx.entity();
        kira_ui::column(Space::S0)
            // The intake entry is all the list offers, so Enter takes it.
            .capture_key_down(move |event, _, cx| {
                if event.keystroke.key == "enter"
                    && let Some(link) = entry.clone()
                {
                    cx.stop_propagation();
                    view.update(cx, |this, cx| {
                        this.create_task(String::new(), link.clone(), cx);
                    });
                }
            })
            .children(attach)
            .child(picker.max_height(f32::from(Extent::H80.px())))
            .into_any_element()
    }

    fn new_tab(&self, add: &AddForm, cx: &mut Context<Self>) -> AnyElement {
        let labelled = |label, cx: &Context<Self>| {
            field(t(cx, label, &[])).orientation(Orientation::Responsive)
        };
        let reading = self
            .link_reading(add, cx)
            .map(|reading| mark("ade-nw-link-reading", subtle(reading)));
        let view = cx.entity();
        column(Space::S4)
            .pad(Space::S4)
            .child(
                labelled(common::FIELD_TITLE_LABEL, cx)
                    .child(form_input("ade-nw-title", &add.title)),
            )
            .child(
                labelled(space::ADE_ADD_LINK_LABEL, cx)
                    .child(form_input("ade-nw-link", &add.link))
                    .children(reading),
            )
            .child(
                labelled(space::COMMON_NOTES_LABEL, cx).child(mark(
                    "ade-nw-notes",
                    div()
                        .h(Extent::H24.px())
                        .relative()
                        .child(add.notes.clone())
                        .children(self.notes_hint(add, cx)),
                )),
            )
            .children(self.host_field(add, cx))
            .child(
                kira_ui::row(Space::S5)
                    .child(
                        primary_button(
                            "ade-nw-add",
                            t(cx, space::ADE_ADD_ADD_TO_TODAY_LABEL, &[]),
                            SubmitTone::Primary,
                        )
                        .size(ButtonSize::Kira)
                        .disabled(self.cant_create(add, cx))
                        .on_press(move |_, cx| {
                            view.update(cx, |this, cx| this.create_from_form(cx));
                        }),
                    )
                    .child(kira_ui::controls::subtle(t(
                        cx,
                        space::ADE_ADD_NO_BRANCHES_YET_HINT,
                        &[("agent", Arg::Text(self.agent_label(cx)))],
                    ))),
            )
            .into_any_element()
    }

    /// The editor has no placeholder of its own.
    fn notes_hint(&self, add: &AddForm, cx: &Context<Self>) -> Option<AnyElement> {
        if !add.notes.read(cx).text(cx).is_empty() {
            return None;
        }
        let words = t(
            cx,
            space::ADE_ADD_NOTES_PLACEHOLDER,
            &[("agent", Arg::Text(self.agent_label(cx)))],
        );
        Some(
            subtle(words)
                .absolute()
                .top(Space::S2.px())
                .left(Space::S4.px())
                .right(Space::S4.px())
                .into_any_element(),
        )
    }

    /// The host select's rows, replaced only when they differ so an open list keeps its cursor.
    fn sync_hosts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(add) = &self.add else {
            return;
        };
        let Some(hosts) = add.hosts.as_ref().and_then(|h| h.0.state(cx).data.cloned()) else {
            return;
        };
        let mut picks = vec![Pick {
            value: SharedString::default(),
            label: t(cx, common::LOCAL_LABEL, &[]).into(),
            disabled: false,
        }];
        for host in &hosts {
            picks.push(Pick {
                value: host.id.clone().into(),
                label: host_option(host, cx).into(),
                disabled: !launchable(&host.state),
            });
        }
        let row = picks.iter().position(|p| p.value == add.host);
        let select = add.host_select.clone();
        let same =
            select.read(cx).selected_index(cx).map(|at| at.row) == row
                && add.host_picks.len() == picks.len()
                && add.host_picks.iter().zip(&picks).all(|(a, b)| {
                    a.value == b.value && a.label == b.label && a.disabled == b.disabled
                });
        if same {
            return;
        }
        if let Some(add) = &mut self.add {
            add.host_picks.clone_from(&picks);
        }
        select.update(cx, |state, cx| {
            state.set_items(picks, window, cx);
            state.set_selected_index(row.map(IndexPath::new), window, cx);
        });
    }

    /// Local or a Docker host. Hidden until a host exists.
    fn host_field(&self, add: &AddForm, cx: &mut Context<Self>) -> Option<AnyElement> {
        let hosts = add.hosts.as_ref()?.0.state(cx).data?.clone();
        if hosts.is_empty() {
            return None;
        }
        let testids: Vec<SharedString> = std::iter::once(SharedString::default())
            .chain(
                hosts
                    .iter()
                    .map(|host| format!("host-picker-{}", host.name).into()),
            )
            .collect();
        let picked = hosts.iter().find(|h| h.id == add.host);
        let hint = picked.and_then(|h| {
            let message = match h.state.as_str() {
                "stopped" => space::HOSTS_PICKER_STOPPED_HINT,
                "absent" => space::HOSTS_PICKER_ABSENT_HINT,
                _ => return None,
            };
            Some(t(cx, message, &[("name", Arg::Text(h.name.clone()))]))
        });
        let label = t(cx, space::HOSTS_PICKER_LABEL, &[]);
        let select = form_select(
            "host-picker",
            &add.host_select,
            label.clone(),
            SelectSize::Kira,
            false,
            false,
            Listed {
                picks: &add.host_picks,
                picked: add.host_select.read(cx).selected_index(cx).map(|at| at.row),
                testids: &testids,
                ..Listed::default()
            },
        );
        Some(
            field(label)
                .child(select)
                .children(hint.map(|hint| mark("host-picker-hint", subtle(hint))))
                .into_any_element(),
        )
    }

    fn add_tabs(&self, current: AddTab, attaching: bool, cx: &mut Context<Self>) -> Div {
        let spec = |tab: AddTab, cx: &mut Context<Self>| {
            let label = t(cx, tab.label(), &[]);
            TabSpec::new(tab.testid(), label).testid(tab.testid())
        };
        let mut specs = Vec::new();
        if !attaching {
            specs.push(spec(AddTab::New, cx));
        }
        specs.push(spec(AddTab::Branch, cx));
        let view = cx.weak_entity();
        let row = tabs("ade-add-tabs", specs, current.testid()).on_select(move |id, _, cx| {
            let tab = if id == AddTab::New.testid() {
                AddTab::New
            } else {
                AddTab::Branch
            };
            view.update(cx, |this, cx| this.pick_add_tab(tab, cx)).ok();
        });
        div().pad_x(Space::S4).pt(Space::S2.px()).child(row)
    }

    fn pick_add_tab(&mut self, tab: AddTab, cx: &mut Context<Self>) {
        if let Some(add) = &mut self.add
            && add.tab != tab
        {
            add.tab = tab;
            if tab == AddTab::Branch {
                self.list_candidates(cx);
            }
            cx.notify();
        }
    }

    pub(super) fn add_popover(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        self.sync_hosts(window, cx);
        let add = self.add.as_ref()?;
        // The notes editor sizes itself on a run of zeros it never shows.
        if kira_ui::mark::RECORDING && add.tab == AddTab::New {
            kira_ui::mark::painted(&"0".repeat(4096));
        }
        let (at, current, attaching) = (add.at, add.tab, add.attach.is_some());
        let body = match current {
            AddTab::New => self.new_tab(self.add.as_ref()?, cx),
            AddTab::Branch => self.branch_tab(cx),
        };
        let tab_row = self.add_tabs(current, attaching, cx);
        let error = self.adding.error().map(|error| {
            mark(
                "ade-add-error",
                div()
                    .pad(Space::S4)
                    .children(kira_ui::forms::error_text([error.to_string()])),
            )
        });
        let view = cx.entity();
        let button = self.add_anchor.get();
        let at = if button == Bounds::default() {
            at
        } else {
            button.bottom_right()
        };
        let draft = if attaching {
            Dismiss::None
        } else {
            Dismiss::Kept
        };
        Some(
            point_popover("ade-add-popover", at)
                .align_end(true)
                .width(ADD_POPOVER_W)
                .flush(true)
                .draft(draft)
                .toggle(self.add_anchor.clone())
                .on_close(move |_, cx| view.update(cx, |this, cx| this.close_add(cx)))
                .child(tab_row)
                .child(body)
                .child(div().children(error))
                .into_any_element(),
        )
    }

    pub(super) fn open_card_add(
        &mut self,
        task_id: String,
        button: Bounds<Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.card_repo.reset();
        self.card_add = Some(CardAdd { task_id, button });
        cx.notify();
    }

    fn close_card_add(&mut self, cx: &mut Context<Self>) {
        self.card_add = None;
        cx.notify();
    }

    pub(super) fn card_add_button(&self, card: &Card, cx: &mut Context<Self>) -> AnyElement {
        let view = cx.entity();
        let task_id = card.task_id.clone();
        let label = t(cx, space::ADE_PLAN_CARD_ADD_ARIA, &[]);
        icon_button("ade-card-add", "add", label)
            .focus_key(format!("ade-card-add-{}", card.task_id))
            .on_press_at(move |bounds, _, cx| {
                view.update(cx, |this, cx| {
                    this.open_card_add(task_id.clone(), bounds, cx)
                });
            })
            .into_any_element()
    }

    /// The repos the task can still take a new branch in.
    pub(super) fn repo_projects(&self, task_id: &str, cx: &Context<Self>) -> Vec<ProjectItem> {
        let taken = self.draft_repos(task_id, cx);
        let repos = self.repos(cx);
        repos
            .iter()
            .filter(|r| !taken.contains(&r.code_repo_id))
            .map(|r| ProjectItem {
                id: r.code_repo_id.clone().into(),
                name: repo_label(&repos, &r.code_repo_id).into(),
                path: r.path.clone().into(),
                current: false,
            })
            .collect()
    }

    fn add_repo(&mut self, code_repo_id: String, cx: &mut Context<Self>) {
        let Some(open) = &self.card_add else {
            return;
        };
        let args = AddTaskRepoArgs {
            task_id: open.task_id.clone(),
            code_repo_id,
            base: None,
        };
        self.card_repo.run(
            cx,
            |this: &mut Self| &mut this.card_repo,
            move |cx| {
                let call = client::call(bridge::ADE_TASK_SERVICE_ADD_TASK_REPO, (args,), cx);
                async move { call.await }
            },
            |_, this, cx| this.close_card_add(cx),
        );
    }

    pub(super) fn card_add_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let open = self.card_add.as_ref()?;
        let model = self.model(cx)?;
        let (_, card) = model.card(&open.task_id)?;
        let projects = self.repo_projects(&open.task_id, cx);
        let (task_id, title, at) = (open.task_id.clone(), card.title.clone(), open.button);
        let (at, opener) = (at.bottom_left(), Rc::new(Cell::new(at)));
        let view = cx.entity();
        let (picked, close, branch) = (view.clone(), view.clone(), view.clone());
        let picker = project_picker(
            "ade-card-add-repo",
            project_options(&projects),
            combobox_labels(cx),
        )
        .placeholder(t(cx, space::ADE_TASK_TAB_ADD_REPO_OPTION, &[]))
        .on_select(move |value, _, cx| {
            picked.update(cx, |this, cx| this.add_repo(value.to_string(), cx));
        })
        .on_close(move |_, cx| close.update(cx, |this, cx| this.close_card_add(cx)));
        let error = self.card_repo.error().map(|error| {
            let line = error_alert("ade-card-add-error", Some(error.to_string()));
            div().p(Space::S2.px()).children(line)
        });
        let add_branch = action_button("ade-card-add-branch")
            .label(format!(
                "{}…",
                t(cx, space::ADE_TASK_TAB_ADD_BRANCH_LABEL, &[])
            ))
            .icon("add")
            .variant(ButtonVariant::Toolbar)
            .on_press(move |window, cx| {
                let (task_id, title) = (task_id.clone(), title.clone());
                branch.update(cx, |this, cx| {
                    this.close_card_add(cx);
                    this.open_add(at, Some((task_id, title)), window, cx);
                });
            });
        let dismiss = view;
        Some(
            point_popover("ade-card-add-menu", at)
                .flush(true)
                .draft(Dismiss::None)
                .toggle(opener)
                .on_close(move |_, cx| dismiss.update(cx, |this, cx| this.close_card_add(cx)))
                .child(picker.max_height(f32::from(Extent::H60.px())))
                .child(div().children(error))
                .child(div().pad(Space::S2).child(add_branch))
                .into_any_element(),
        )
    }
}

/// Candidate branches as picker options; several repos get a group each.
pub(super) fn candidate_options(
    data: &CandidateBranchesResult,
    repos: &[Repo],
    cx: &gpui::App,
) -> Candidates {
    let seen = seen_of(data);
    let translator = Translator::new(Clock::locale(cx).clone());
    let now = Clock::now(cx).as_millisecond();
    let mut groups: Vec<PickerGroup> = Vec::new();
    let mut ids: Vec<&str> = data
        .branches
        .iter()
        .map(|b| b.code_repo_id.as_str())
        .collect();
    ids.sort_unstable();
    ids.dedup();
    let several = ids.len() > 1;
    if several {
        groups = ids
            .iter()
            .map(|id| PickerGroup {
                id: SharedString::from((*id).to_string()),
                label: repo_label(repos, id).into(),
            })
            .collect();
        groups.sort_by_key(|group| group.label.to_lowercase());
    }
    let mut picks = Vec::new();
    let options = data
        .branches
        .iter()
        .map(|b| {
            let repo = repo_label(repos, &b.code_repo_id);
            let twice = data.branches.iter().filter(|o| o.name == b.name).count() > 1;
            let value: SharedString = if twice {
                format!("{} ({repo})", b.name).into()
            } else {
                b.name.clone().into()
            };
            picks.push((value.clone(), b.code_repo_id.clone(), b.name.clone()));
            let author = if b.mine {
                t(cx, common::PICKER_YOU_LABEL, &[])
            } else {
                b.author.clone()
            };
            let source = if b.remote_only {
                t(cx, space::ADE_ADD_REMOTE_ONLY_STATUS, &[])
            } else {
                b.upstream.clone()
            };
            let worktree = if b.worktree {
                t(cx, space::ADE_ADD_WORKTREE_STATUS, &[])
            } else {
                String::new()
            };
            let detail = [
                if several { repo.clone() } else { String::new() },
                source,
                author,
                worktree,
                format::relative(&translator, b.last_commit_at, now),
            ]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
            let mut option = PickerOption::new(value, b.name.clone())
                .detail(detail)
                .current(b.current);
            option.keywords = vec![
                repo.into(),
                b.author.clone().into(),
                b.upstream.clone().into(),
            ];
            if !b.subject.is_empty() {
                option = option.tip(b.subject.clone());
            }
            if several {
                option = option.group(b.code_repo_id.clone());
            }
            option
        })
        .collect();
    Candidates {
        seen,
        options: Rc::new(options),
        groups,
        picks,
    }
}

fn seen_of(data: &CandidateBranchesResult) -> Vec<(String, String)> {
    data.branches
        .iter()
        .map(|b| (b.code_repo_id.clone(), b.name.clone()))
        .collect()
}

pub(super) fn combobox_labels(cx: &Context<PlanView>) -> ComboboxLabels {
    ComboboxLabels::new(
        t(cx, common::ACTION_SHOW_MORE_LABEL, &[]),
        t(cx, common::PICKER_CURRENT_LABEL, &[]),
    )
}

/// A host that cannot take the task stays listed, with its state.
fn host_option(host: &HostView, cx: &gpui::App) -> String {
    let label = host_label(host, cx);
    if launchable(&host.state) {
        return label;
    }
    let state = match host.state.as_str() {
        "building" => space::HOSTS_STATE_BUILDING_STATUS,
        "reconnecting" => space::HOSTS_STATE_RECONNECTING_STATUS,
        "offline" => space::HOSTS_STATE_OFFLINE_STATUS,
        _ => space::HOSTS_STATE_ERROR_STATUS,
    };
    let state = t(cx, state, &[]);
    t(
        cx,
        common::WITH_DETAIL_LABEL,
        &[("first", Arg::Text(label)), ("second", Arg::Text(state))],
    )
}

fn launchable(state: &str) -> bool {
    matches!(state, "absent" | "stopped" | "starting" | "connected")
}
