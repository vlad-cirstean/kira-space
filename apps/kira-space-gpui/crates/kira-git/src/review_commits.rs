//! The reviewed commits, newest first; an open one lists its files under it.

use gpui_component::h_flex;
use gpui_component::v_flex;
use kira_ui::ThumbsOf as _;
use kira_ui::controls::{clipped, muted};
use kira_ui::scale::REVIEW_HEAD_H;
use kira_ui::scale::REVIEW_NOTE_H;
use kira_ui::scale::Space;
use kira_ui::style::KiraStyle as _;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext as _, Context, ElementId, Entity, FocusHandle,
    InteractiveElement as _, IntoElement, KeyDownEvent, Overflow, ParentElement as _, Pixels,
    Point, Role, Size, StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
    prelude::FluentBuilder as _, px, size,
};
use gpui_component::{VirtualListScrollHandle, v_virtual_list};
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
    ButtonSize, ButtonVariant, MenuAt, Press, RowMenu as _, action_button, tool_button,
};
use kira_ui::icon::icon;
use kira_ui::list::{ListHandle, ListRow, Roving, roving, row_action, row_press};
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
    scroll: VirtualListScrollHandle,
    handle: ListHandle,
    focus: FocusHandle,
    /// The row that holds the tab stop.
    active: Option<String>,
    open: HashMap<String, Open>,
    translator: Option<Translator>,
    /// The targets the files and comments stores were last given.
    pub(crate) compared: Option<review_files::Target>,
    pub(crate) commented: Option<review_comments::Target>,
}

impl Commits {
    pub(crate) fn new(cx: &mut Context<ReviewView>) -> Self {
        Self {
            scroll: VirtualListScrollHandle::new(),
            handle: ListHandle::new(),
            focus: cx.focus_handle(),
            active: None,
            open: HashMap::new(),
            translator: None,
            compared: None,
            commented: None,
        }
    }

    /// Another range: its rows start over.
    pub(crate) fn forget(&mut self) {
        self.open.clear();
        self.active = None;
        self.scroll = VirtualListScrollHandle::new();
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
        let filter = self.filter.read(cx).value().to_string();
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
        let sizes: Rc<Vec<Size<Pixels>>> = Rc::new(
            (0..count)
                .map(|row| {
                    size(
                        px(0.0),
                        px(REVIEW_HEAD_H + heights.get(&row).copied().unwrap_or(0.0)),
                    )
                })
                .collect(),
        );
        let kept = self
            .focused_offscreen(&sizes, window, cx)
            .map(|(row, top)| {
                let element = self.commit_row(row, count, &heights, window, cx);
                let height = sizes[row as usize].height;
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(top)
                    .h(height)
                    .child(element)
            });
        let drawn = heights.clone();
        let mut list = v_virtual_list(
            cx.entity(),
            "review-commit-list",
            sizes,
            move |view: &mut Self, range: Range<usize>, window, cx| {
                range
                    .map(|row| view.commit_row(row as u32, count, &drawn, window, cx))
                    .collect()
            },
        )
        .with_scroll_handle(&self.commits.scroll)
        .track_scroll(&self.commits.scroll);
        list.style().overflow.y = Some(Overflow::Scroll);
        let view = cx.weak_entity();
        let viewport = div()
            .id("review-commit-rows")
            .role(Role::Tree)
            .aria_label(t(cx, common::MODULE_COMMITS_LABEL, &[]))
            .track_focus(&self.commits.focus)
            .on_key_down(move |event, window, cx| {
                let keys = view.update(cx, |this, cx| this.commit_key(event, window, cx));
                // Run outside the update: the callbacks update this view.
                if let Some(keys) = keys.ok().flatten() {
                    keys.key_down(event, window, cx);
                }
            })
            .flex_1()
            .min_h_0()
            .relative()
            .overflow_hidden()
            .child(list.thumbs_of(&*self.commits.scroll))
            .children(kept);
        let viewport =
            mark("review-commit-rows", viewport).scroll(self.commits.scroll.base_handle());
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

    /// The focused row and its top from the viewport's, once it scrolls out of view: the list
    /// unmounts it, and the focus and its keys would go with it.
    fn focused_offscreen(
        &self,
        sizes: &[Size<Pixels>],
        window: &Window,
        cx: &Context<Self>,
    ) -> Option<(u32, Pixels)> {
        let sha = self.commits.handle.focused_row(window)?;
        let store = self.review.read(cx).store();
        let row = (0..store.len()).find(|row| store.sha(*row) == sha.as_ref())?;
        let scroll = self.commits.scroll.base_handle();
        let top: Pixels = sizes[..row as usize].iter().map(|s| s.height).sum();
        let top = top + scroll.offset().y;
        // The list draws the rows crossing the viewport and one past it.
        let next = sizes.get(row as usize).map_or(px(0.0), |s| s.height);
        let above = top + next <= px(0.0);
        let below = top - next >= scroll.bounds().size.height;
        (above || below).then_some((row, top))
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
        let menu: MenuAt = {
            let this = cx.weak_entity();
            let (sha, subject) = (sha.clone(), subject.clone());
            Rc::new(move |at, window: &mut Window, cx: &mut App| {
                this.update(cx, |this, cx| {
                    this.commit_menu(sha.clone(), subject.clone(), at, window, cx);
                })
                .ok();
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
            .children(expanded)
            .row_menu(&focus, menu);
        mark(testid, item)
            .focus(&focus)
            .flag("expanded", open)
            .data("tabindex", if stop { "0" } else { "-1" })
            .data("posinset", (row + 1).to_string())
            .data("setsize", count.to_string())
            .into_any_element()
    }

    /// Arrows, Home, End and the tree keys among the commits; Escape closes the focused one.
    fn commit_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Roving> {
        // A key inside an open tree is the tree's.
        let focused = self.commits.handle.focused_row(window)?;
        let review = self.review.read(cx);
        let store = review.store();
        if event.keystroke.key == "escape" {
            if review.expanded(&focused).is_some() {
                self.review
                    .update(cx, |review, cx| review.toggle(&focused, cx));
                cx.stop_propagation();
            }
            return None;
        }
        // Only these reach the keys below: a row per commit is not built for any other.
        let key = event.keystroke.key.as_str();
        if !matches!(
            key,
            "enter" | "space" | "up" | "down" | "home" | "end" | "left" | "right"
        ) {
            return None;
        }
        let rows: Vec<ListRow> = (0..store.len())
            .map(|row| {
                let sha = store.sha(row);
                let mut item = ListRow::new(sha.clone(), "review-row-header");
                item.has_children = true;
                item.expanded = review.expanded(&sha).is_some();
                item
            })
            .collect();
        let (moved, view) = (cx.weak_entity(), cx.weak_entity());
        let toggle_at = Rc::new(move |at: usize, cx: &mut App| {
            view.update(cx, |this, cx| {
                let sha = this.review.read(cx).store().sha(at as u32);
                this.review.update(cx, |review, cx| review.toggle(&sha, cx));
                cx.notify();
            })
            .ok();
        });
        let toggled = toggle_at.clone();
        let keys = roving(rows, &self.commits.handle)
            .on_move(move |to, _, cx| {
                moved
                    .update(cx, |this, cx| {
                        let sha = this.review.read(cx).store().sha(to as u32);
                        this.commits
                            .scroll
                            .scroll_to_item(to, gpui::ScrollStrategy::Nearest);
                        this.commits.active = Some(sha);
                        cx.notify();
                    })
                    .ok();
            })
            // Enter alone toggles, as on web: Space does nothing on a commit row.
            .on_open(move |at, _, cx| toggle_at(at, cx))
            .on_toggle(move |at, _, _, cx| toggled(at, cx));
        Some(keys)
    }
}
