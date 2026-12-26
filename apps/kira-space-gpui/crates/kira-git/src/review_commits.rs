//! The reviewed commits, newest first; an open one lists its files under it.

use gpui_component::h_flex;
use gpui_component::v_flex;
use kira_ui::controls::{clipped, muted};
use kira_ui::scale::REVIEW_HEAD_H;
use kira_ui::scale::REVIEW_NOTE_H;
use kira_ui::scale::Space;
use kira_ui::style::KiraStyle as _;
use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext as _, Context, ElementId, Empty, Entity, InteractiveElement as _,
    IntoElement, KeyDownEvent, ParentElement as _, Pixels, Point, Role,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
    prelude::FluentBuilder as _, px,
};
use kira_core::announce::announce;
use kira_core::clock::Clock;
use kira_core::dialogs::context_menu::{Entry, MenuItem};
use kira_core::settings::SettingsStore;
use kira_core::text::t;
use kira_core::view::overlays;
use kira_core::view::query_state::{QueryState, QueryVariant, query_state};
use kira_git_state::commit_detail::Detail;
use kira_git_state::host::CommitFile;
use kira_git_state::review::Review;
use kira_git_state::{review_comments, review_files};
use kira_i18n::Translator;
use kira_i18n::format;
use kira_i18n::messages::catalog::{common, git};
use kira_review::changed::{ChangedFiles, FilesEvent};
use kira_ui::controls::{
    ButtonSize, ButtonVariant, Press, action_button, is_menu_key, tool_button,
};
use kira_ui::icon::icon;
use kira_ui::list::{ListHandle, ListRow, Roving, row_action, row_press, virtual_list};
use kira_ui::mark::{mark, text};
use kira_ui::tokens::{colours, lengths};

use crate::detail_pane::{opened, opened_all, went_to};
use crate::pane::{copy_item, copy_path_item};
use crate::review::ReviewView;
use crate::view::load_more_label;

/// Rows of an open commit's files before the tree scrolls inside.
const CAP: usize = 12;

/// The files of an open commit.
struct Open {
    files: Entity<ChangedFiles>,
    _subscriptions: [Subscription; 2],
}

pub(crate) struct Commits {
    handle: ListHandle,
    /// The row that holds the tab stop.
    active: Option<String>,
    open: HashMap<String, Open>,
    /// One list row per loaded commit, kept until the review moves.
    pub(crate) rows: Option<Rc<Vec<ListRow>>>,
    translator: Option<Translator>,
    /// The targets the files and comments stores were last given.
    pub(crate) compared: Option<review_files::Target>,
    pub(crate) commented: Option<review_comments::Target>,
}

impl Commits {
    pub(crate) fn new() -> Self {
        Self {
            handle: ListHandle::keeping_scroll(),
            active: None,
            open: HashMap::new(),
            rows: None,
            translator: None,
            compared: None,
            commented: None,
        }
    }

    /// Another range: its rows start over.
    pub(crate) fn forget(&mut self) {
        self.open.clear();
        self.rows = None;
        self.active = None;
        self.handle = ListHandle::keeping_scroll();
    }
}

impl ReviewView {
    /// The file tree of an open commit, made on the first draw of its row.
    fn expansion(
        &mut self,
        sha: &str,
        detail: &Entity<Detail>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<ChangedFiles> {
        if let Some(open) = self.commits.open.get(sha) {
            return open.files.clone();
        }
        let mode = self.list_mode;
        let files = cx.new(|cx| ChangedFiles::new(mode, window, cx));
        let subscriptions = [
            cx.observe(detail, |_, _, cx| cx.notify()),
            cx.subscribe_in(&files, window, {
                let (sha, detail) = (sha.to_owned(), detail.clone());
                move |this, files, event: &FilesEvent, window, cx| {
                    let (file, pinned) = match *event {
                        FilesEvent::Open { file, pinned } => (file, pinned),
                        FilesEvent::Menu { file, at } => {
                            if let Some(file) = files.read(cx).file(file) {
                                let path = file.path.clone();
                                this.file_menu(sha.clone(), path, at, window, cx);
                            }
                            return;
                        }
                        FilesEvent::Parent(_) => return,
                    };
                    let Some(path) = files.read(cx).file(file).map(|f| f.path.clone()) else {
                        return;
                    };
                    let parent_index = Some(detail.read(cx).parent());
                    if let Some(host) = this.host(cx) {
                        let open = CommitFile {
                            sha: sha.clone(),
                            path,
                            parent_index,
                            pinned,
                            fallback_sha: None,
                        };
                        let path = open.path.clone();
                        let opening = host.open_in_editor(open, cx);
                        // A preview follows every arrow key, so only a failure is said.
                        cx.spawn(async move |_, cx| {
                            let Err(error) = opening.await else { return };
                            cx.update(|cx| announce(opened(&path, Some(error), cx), cx));
                        })
                        .detach();
                    }
                }
            }),
        ];
        let open = Open {
            files: files.clone(),
            _subscriptions: subscriptions,
        };
        self.commits.open.insert(sha.to_owned(), open);
        files
    }

    /// The menu of a file of commit `sha`.
    fn file_menu(
        &mut self,
        sha: String,
        path: String,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let view = cx.weak_entity();
        let entry = Entry::new(
            "goToFile",
            t(cx, common::GO_TO_FILE_LABEL, &[]),
            "go-to-file",
        );
        let target = path.clone();
        let go_to = MenuItem::item(entry, move |cx| {
            view.update(cx, |this, cx| this.go_to_file(&sha, target.clone(), cx))
                .ok();
        });
        let copy = copy_path_item(path, announce, cx);
        overlays::open_menu(window, at, vec![go_to, copy], cx);
    }

    /// The menu of commit `sha`: its row may be unmounted, so it holds its own texts.
    fn commit_menu(
        &mut self,
        sha: String,
        subject: String,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.commits.active = Some(sha.clone());
        let items = vec![
            copy_item(
                "copySha",
                git::MENU_COPY_SHA_LABEL,
                git::COPY_FULL_SHA_ANNOUNCE,
                sha,
                announce,
                cx,
            ),
            copy_item(
                "copyMessage",
                git::MENU_COPY_COMMIT_MESSAGE_LABEL,
                git::COPY_COMMIT_MESSAGE_ANNOUNCE,
                subject,
                announce,
                cx,
            ),
        ];
        overlays::open_menu(window, at, items, cx);
        cx.notify();
    }

    fn go_to_file(&mut self, sha: &str, path: String, cx: &mut Context<Self>) {
        let Some(host) = self.host(cx) else {
            return;
        };
        let go = host.go_to_file(sha, &path, 1, cx);
        cx.spawn(async move |_, cx| {
            let message = went_to(go, path, cx).await;
            cx.update(|cx| announce(message, cx));
        })
        .detach();
    }

    /// Brings every open tree in line and returns the height of its row's body.
    fn bodies(&mut self, window: &mut Window, cx: &mut Context<Self>) -> HashMap<u32, f32> {
        let open: Vec<(u32, String, Entity<Detail>)> = {
            let review = self.review.read(cx);
            let store = review.store();
            review
                .expanded_commits()
                .filter_map(|(sha, detail)| {
                    Some((store.row_of_sha(sha)?, sha.to_owned(), detail.clone()))
                })
                .collect()
        };
        let filter = self.list_filter.clone();
        let mode = self.list_mode;
        let mut heights = HashMap::new();
        for (row, sha, detail) in open {
            let files = self.expansion(&sha, &detail, window, cx);
            let read = detail.read(cx).detail().map(|d| d.files.clone());
            let height = match read {
                Some(changed) => {
                    files.update(cx, |files, cx| {
                        files.set_files(&changed, cx);
                        files.embed(&filter, mode, cx);
                    });
                    let rows = files.read(cx).row_count().clamp(1, CAP);
                    rows as f32 * f32::from(kira_ui::style::row_height()) + lengths::S_2
                }
                None => REVIEW_NOTE_H,
            };
            heights.insert(row, height);
        }
        heights
    }

    pub(crate) fn commit_list(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.commits.translator.is_none() {
            self.commits.translator = Some(Translator::new(Clock::locale(cx).clone()));
        }
        let heights = Rc::new(self.bodies(window, cx));
        let review = self.review.read(cx);
        let count = review.store().len();
        let stale = review.stale();
        let walk = review.walk();
        let remaining = walk.remaining;
        let more = !walk.exhausted && (review.loading_more() || remaining > 0);
        let loading_more = review.loading_more();
        let page = self
            .session
            .read(cx)
            .settings
            .read(cx)
            .get()
            .kira_space_graph_page_size;
        let label = if loading_more {
            t(cx, common::STATE_LOADING_LOADING, &[])
        } else {
            load_more_label(false, remaining, page, cx)
        };
        let rows = match &self.commits.rows {
            Some(rows) if rows.len() == count as usize => rows.clone(),
            _ => {
                let review = self.review.read(cx);
                let rows: Rc<Vec<ListRow>> = Rc::new(
                    (0..count)
                        .map(|row| {
                            let sha = review.store().sha(row);
                            let expanded = review.expanded(&sha).is_some();
                            let mut item = ListRow::new(sha, "review-row-header");
                            item.has_children = true;
                            item.expanded = expanded;
                            item
                        })
                        .collect(),
                );
                self.commits.rows = Some(rows.clone());
                rows
            }
        };
        let tall = (0..count)
            .map(|row| px(REVIEW_HEAD_H + heights.get(&row).copied().unwrap_or(0.0)))
            .collect();
        let view = cx.weak_entity();
        let (drawn, opened, toggled, menued, moved, focused) = (
            view.clone(),
            view.clone(),
            view.clone(),
            view.clone(),
            view.clone(),
            view,
        );
        let bodies = heights.clone();
        let list = virtual_list(
            "review-commit-rows",
            rows,
            px(REVIEW_HEAD_H),
            move |at, window, cx| {
                drawn
                    .update(cx, |this, cx| {
                        this.commit_row(at.index as u32, count, &bodies, window, cx)
                    })
                    .unwrap_or_else(|_| Empty.into_any_element())
            },
        )
        .handle(&self.commits.handle)
        .row_heights(tall)
        .tree(true)
        .own_press()
        .label(t(cx, common::MODULE_COMMITS_LABEL, &[]))
        .on_active_change(move |sha, _, cx| {
            let sha = sha.to_owned();
            moved
                .update(cx, |this, cx| {
                    this.commits.active = Some(sha);
                    cx.notify();
                })
                .ok();
        })
        .on_row_focus(move |row, _, cx| {
            focused
                .update(cx, |this, cx| {
                    let sha = this.review.read(cx).store().sha(row as u32);
                    this.commits.active = Some(sha);
                    cx.notify();
                })
                .ok();
        })
        // Enter alone toggles, as on web: Space does nothing on a commit row.
        .on_open(move |row, _, cx| {
            opened
                .update(cx, |this, cx| this.toggle_commit(row, cx))
                .ok();
        })
        .on_toggle(move |row, _, _, cx| {
            toggled
                .update(cx, |this, cx| this.toggle_commit(row, cx))
                .ok();
        })
        .on_menu(move |row, at, window, cx| {
            menued
                .update(cx, |this, cx| {
                    let store = this.review.read(cx).store();
                    let (sha, subject) = (store.sha(row as u32), store.subject(row as u32));
                    let subject = subject.to_owned();
                    this.commit_menu(sha, subject, at, window, cx);
                })
                .ok();
        });
        let viewport = div()
            .flex_1()
            .min_h_0()
            // Escape closes the focused commit.
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key != "escape" {
                    return;
                }
                let Some(sha) = this.commits.handle.focused_row(window) else {
                    return;
                };
                if this.review.read(cx).expanded(&sha).is_some() {
                    this.review.update(cx, |review, cx| review.toggle(&sha, cx));
                    cx.stop_propagation();
                }
            }))
            .child(list);
        let banner = stale.then(|| {
            let refresh = cx.listener(|this, (): &(), _, cx| {
                this.commits.forget();
                this.review.update(cx, Review::acknowledge_stale);
            });
            let line = h_flex()
                .id("review-stale-banner")
                .role(Role::Status)
                .flex_none()
                .justify_between()
                .pad_x(Space::S2)
                .child(text(t(cx, git::REVIEW_STALE_STATUS, &[])))
                .child(
                    tool_button(
                        "review-stale-refresh",
                        "refresh",
                        t(cx, common::ACTION_REFRESH_LABEL, &[]),
                    )
                    .on_press(move |window, cx| refresh(&(), window, cx)),
                );
            mark("review-stale-banner", line)
        });
        let load = more.then(|| {
            let load = cx.listener(|this, (): &(), _, cx| {
                this.review.update(cx, |review, cx| review.load_more(1, cx));
            });
            div()
                .flex()
                .flex_none()
                .justify_center()
                .pad(Space::S2)
                .child(
                    action_button("review-load-more-button")
                        .variant(ButtonVariant::Toolbar)
                        .size(ButtonSize::Kira)
                        .icon("fold-down")
                        .label(label)
                        .pending(loading_more)
                        .on_press(move |window, cx| load(&(), window, cx)),
                )
        });
        v_flex()
            .flex_1()
            .min_h_0()
            .children(banner)
            .child(viewport)
            .children(load)
            .into_any_element()
    }

    fn toggle_commit(&mut self, row: usize, cx: &mut Context<Self>) {
        let sha = self.review.read(cx).store().sha(row as u32);
        self.review.update(cx, |review, cx| review.toggle(&sha, cx));
        cx.notify();
    }

    fn date(&self, seconds: i64, cx: &Context<Self>) -> String {
        match &self.commits.translator {
            Some(translator) if SettingsStore::get(cx).appearance.date_format != "absolute" => {
                format::age_compact(translator, seconds, Clock::now(cx).as_millisecond())
            }
            _ => format::absolute_utc(seconds),
        }
    }

    fn commit_row(
        &mut self,
        row: u32,
        count: u32,
        heights: &HashMap<u32, f32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let store = self.review.read(cx).store();
        if row >= store.len() {
            return div().into_any_element();
        }
        let sha = store.sha(row);
        let short = store.short_sha(row);
        let subject = store.subject(row).to_owned();
        let author = store.author(row);
        let (name, stamp) = (author.name.to_owned(), i64::from(author.timestamp));
        let body = heights.get(&row).copied();
        let open = body.is_some();
        let stop = match &self.commits.active {
            Some(active) => *active == sha,
            None => row == 0,
        };
        let focus = self.commits.handle.row_focus(&sha, stop, cx);
        let testid = format!("review-row-{sha}");
        let toggled = sha.clone();
        let toggle = move |this: &mut Self, cx: &mut Context<Self>| {
            this.commits.active = Some(toggled.clone());
            this.review
                .update(cx, |review, cx| review.toggle(&toggled, cx));
            cx.notify();
        };
        let press = {
            let this = cx.weak_entity();
            Rc::new(move |_: &mut Window, cx: &mut App| {
                this.update(cx, |this, cx| toggle(this, cx)).ok();
            }) as Press
        };
        let all = {
            let sha = sha.clone();
            cx.listener(move |this, (): &(), _, cx| {
                let Some(host) = this.host(cx) else {
                    return;
                };
                let opening = host.open_all_changes(&sha, None, cx);
                cx.spawn(async move |_, cx| {
                    let outcome = opening.await;
                    cx.update(|cx| announce(opened_all(outcome, cx), cx));
                })
                .detach();
            })
        };
        let graph = {
            let sha = sha.clone();
            cx.listener(move |this, (): &(), _, cx| {
                if let Some(host) = this.host(cx)
                    && !host.reveal_in_graph(&this.session, &sha, cx)
                {
                    announce(t(cx, git::REVIEW_COMMIT_NO_GRAPH_ERROR, &[]), cx);
                }
            })
        };
        let lines = v_flex()
            .flex_1()
            .min_w_0()
            .child(clipped(subject.clone()))
            .child(
                muted(name)
                    .flex()
                    .gap_by(Space::S2)
                    .truncate()
                    .child(text("·"))
                    .child(text(self.date(stamp, cx)))
                    .child(text("·"))
                    .child(text(short)),
            );
        let actions = div()
            .flex()
            .flex_none()
            .child(
                tool_button(
                    format!("{testid}-open-all"),
                    "diff-multiple",
                    t(cx, git::COMMIT_OPEN_ALL_CHANGES_TOOLTIP, &[]),
                )
                .on_press(move |window, cx| all(&(), window, cx)),
            )
            .child(
                tool_button(
                    format!("{testid}-open-graph"),
                    "git-commit",
                    t(cx, git::REVIEW_COMMIT_OPEN_IN_GRAPH_TOOLTIP, &[]),
                )
                .on_press(move |window, cx| graph(&(), window, cx)),
            );
        // Enter on the focused row toggles it (`commit_key`); the header is the pointer's way.
        let header = kira_ui::row(Space::S2)
            .id(ElementId::Name(format!("{testid}-header").into()))
            .flex_none()
            .h(px(REVIEW_HEAD_H))
            .pad_x(Space::S2)
            .cursor_pointer()
            .hover(|s| s.bg(colours::BG_ELEVATED.hsla()))
            .child(icon(if open {
                "chevron-down"
            } else {
                "chevron-right"
            }))
            .child(lines)
            .child(row_action(mark("review-row-actions", actions)));
        let header = row_press(header, move |window, cx| press(window, cx));
        let expanded = body.map(|height| {
            let detail = self.review.read(cx).expanded(&sha).cloned();
            let (read, error) = detail.map_or((false, None), |detail| {
                let detail = detail.read(cx);
                (detail.detail().is_some(), detail.error().map(str::to_owned))
            });
            let content = match (read, error) {
                (true, _) => self
                    .commits
                    .open
                    .get(&sha)
                    .map(|open| open.files.clone().into_any_element()),
                (false, Some(error)) => Some(
                    query_state(
                        QueryVariant::Inline,
                        QueryState::Failed {
                            message: t(
                                cx,
                                git::DETAIL_LOAD_ERROR_ERROR,
                                &[("error", error.into())],
                            )
                            .into(),
                            retry: None,
                        },
                        cx,
                    )
                    .element(),
                ),
                (false, None) => {
                    Some(query_state(QueryVariant::Inline, QueryState::Loading, cx).element())
                }
            };
            // A press in the files is not the row's.
            row_action(
                div()
                    .flex_1()
                    .min_w_0()
                    .h(px(height))
                    .pl(Space::S4.px())
                    // A key inside the open tree is the tree's, not the commits'.
                    .on_key_down(|event, _, cx| {
                        let stroke = &event.keystroke;
                        if Roving::takes(&stroke.key) || is_menu_key(stroke) {
                            cx.stop_propagation();
                        }
                    })
                    .children(content),
            )
        });
        let item = div()
            .id(ElementId::Name(testid.clone().into()))
            .track_focus(&focus)
            .role(Role::TreeItem)
            .aria_label(subject)
            .aria_expanded(open)
            .aria_position_in_set(row as usize + 1)
            .aria_size_of_set(count as usize)
            .flex()
            .flex_col()
            .w_full()
            .h(px(REVIEW_HEAD_H + body.unwrap_or(0.0)))
            .when(focus.is_focused(window), |el| {
                el.bg(colours::BG_ELEVATED.hsla())
            })
            .child(mark("review-row-header", header))
            .children(expanded);
        mark(testid, item)
            .focus(&focus)
            .flag("expanded", open)
            .data("tabindex", if stop { "0" } else { "-1" })
            .data("posinset", (row + 1).to_string())
            .data("setsize", count.to_string())
            .into_any_element()
    }
}
