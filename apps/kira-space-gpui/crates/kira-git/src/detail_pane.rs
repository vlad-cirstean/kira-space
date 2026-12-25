//! The selected commit beside the graph: its subject and facts, the rest behind "Show more", and
//! the files it changed.

use kira_core::text::short_sha;
use kira_ui::ThumbsOf as _;
use kira_ui::controls::empty_state;
use std::ops::Range;

use gpui::{
    AnyElement, App, AsyncApp, ClipboardItem, Context, Entity, EventEmitter, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, Role, ScrollHandle,
    SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
    prelude::FluentBuilder as _, px,
};
use gpui_component::ActiveTheme as _;
use kira_core::clock::Clock;
use kira_core::dialogs::context_menu::{Entry, MenuItem};
use kira_core::tabs::store::TabsStore;
use kira_core::text::t;
use kira_git_state::host::{CommitFile, GoneTo};
use kira_git_state::session::GitSession;
use kira_git_state::store::DecorationRef;
use kira_git_state::view_state::FileListMode;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, git};
use kira_i18n::{Arg, format};
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button, badge};
use kira_ui::mark::{mark, text};
use kira_ui::overlay::tooltip_card;
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::tokens::{colours, lengths};
use kira_wire::gitrpc::ChangeRequestLookup;
use kira_wire::porcelain::{CommitDetail, CommitIdentity, CommitTrailer};

use crate::badges::{change_request_state, ref_badges};
use crate::list::row_metrics;
use crate::pane::{FilePane, PaneEvent, PaneFiles, pane_head};

/// What the host of pull requests is called.
struct Words {
    label: String,
    change_request: String,
    noun: String,
}

pub(crate) struct CommitPane {
    pane: PaneFiles,
    expanded: bool,
    scroll: ScrollHandle,
    _subscriptions: [Subscription; 3],
}

impl EventEmitter<PaneEvent> for CommitPane {}

impl CommitPane {
    pub(crate) fn new(
        session: Entity<GitSession>,
        tabs: Entity<TabsStore>,
        code_repo_id: &str,
        mode: FileListMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let pane = PaneFiles::new(session, tabs, code_repo_id, mode, window, cx);
        let detail = pane.session.read(cx).detail.clone();
        let requests = pane.session.read(cx).change_requests.clone();
        let subscriptions = [
            cx.observe_in(&detail, window, |this: &mut Self, _, window, cx| {
                this.sync(window, cx)
            }),
            cx.observe(&requests, |_, _, cx| cx.notify()),
            cx.subscribe_in(&pane.tree, window, Self::on_files),
        ];
        let mut this = Self {
            pane,
            expanded: false,
            scroll: ScrollHandle::new(),
            _subscriptions: subscriptions,
        };
        this.sync(window, cx);
        this
    }

    /// Brings the tree in line with the selected commit and parent.
    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let detail = self.pane.session.read(cx).detail.clone();
        let detail = detail.read(cx);
        let sha = detail.sha().map(str::to_owned);
        let parent = usize::try_from(detail.parent()).unwrap_or(0);
        let read = detail.detail().cloned();
        if self.pane.shown != sha {
            self.pane.shown = sha;
            self.expanded = false;
            self.pane.tree.update(cx, |files, cx| files.reset(cx));
        }
        if let Some(commit) = read {
            let labels = self.parent_labels(&commit, cx);
            self.pane.tree.update(cx, |files, cx| {
                files.set_parents(labels, parent, window, cx);
                files.set_files(&commit.files, cx);
            });
        }
        cx.notify();
    }

    fn parent_labels(&self, commit: &CommitDetail, cx: &App) -> Vec<SharedString> {
        let graph = self.pane.session.read(cx).graph.read(cx);
        let store = graph.store();
        commit
            .parents
            .iter()
            .enumerate()
            .map(|(at, sha)| {
                let number = Arg::Count(at as i64 + 1);
                let short = short_sha(sha).to_owned();
                let subject = store.row_of_sha(sha).map(|row| store.subject(row));
                let label = match subject {
                    Some(subject) => t(
                        cx,
                        git::FILE_TREE_PARENT_LABEL,
                        &[
                            ("number", number),
                            ("sha", short.into()),
                            ("subject", subject.into()),
                        ],
                    ),
                    None => t(
                        cx,
                        git::FILE_TREE_PARENT_NO_SUBJECT_LABEL,
                        &[("number", number), ("sha", short.into())],
                    ),
                };
                label.into()
            })
            .collect()
    }

    fn say(&mut self, message: String, cx: &mut Context<Self>) {
        cx.emit(PaneEvent::Say(message));
    }

    /// Runs `task` and announces what it says.
    fn announce_after(&self, task: gpui::Task<Option<String>>, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            if let Some(message) = task.await {
                this.update(cx, |this, cx| this.say(message, cx)).ok();
            }
        })
        .detach();
    }

    /// The commit on show and the parent its files are listed against.
    fn shown_commit(&self, cx: &App) -> Option<(String, i64)> {
        let detail = self.pane.session.read(cx).detail.read(cx);
        Some((detail.sha()?.to_owned(), detail.parent()))
    }

    fn go_to_file(&mut self, path: String, cx: &mut Context<Self>) {
        let sha = self
            .pane
            .session
            .read(cx)
            .detail
            .read(cx)
            .sha()
            .map(str::to_owned);
        let (Some(sha), Some(host)) = (sha, self.pane.host(cx)) else {
            return;
        };
        let go = host.go_to_file(&sha, &path, 1, cx);
        let task = cx.spawn(async move |_, cx| Some(went_to(go, path, cx).await));
        self.announce_after(task, cx);
    }

    fn open_all(&mut self, cx: &mut Context<Self>) {
        let Some((sha, parent)) = self.shown_commit(cx) else {
            return;
        };
        let Some(host) = self.pane.host(cx) else {
            return;
        };
        let open = host.open_all_changes(&sha, Some(parent), cx);
        let task = cx.spawn(async move |_, cx| {
            let outcome = open.await;
            Some(cx.update(|cx| opened_all(outcome, cx)))
        });
        self.announce_after(task, cx);
    }

    fn open_change_request(&mut self, number: i64, cx: &mut Context<Self>) {
        let Some(host) = self.pane.host(cx) else {
            return;
        };
        let noun = self.words(cx).noun;
        let open = host.open_change_request(number, cx);
        let task = cx.spawn(async move |_, cx| {
            let error = open.await.err()?;
            Some(cx.update(|cx| {
                t(
                    cx,
                    git::ASYNC_OPEN_CHANGE_REQUEST_ERROR,
                    &[("changeRequestNoun", noun.into()), ("error", error.into())],
                )
            }))
        });
        self.announce_after(task, cx);
    }

    fn copy(&mut self, value: String, said: Message, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(value));
        let message = t(cx, said, &[]);
        self.say(message, cx);
    }

    fn words(&self, cx: &App) -> Words {
        let requests = self.pane.session.read(cx).change_requests.read(cx);
        if let Some(host) = requests.host() {
            return Words {
                label: host.label.clone(),
                change_request: host.change_request.clone(),
                noun: host.change_request_noun.clone(),
            };
        }
        let change_request = t(cx, common::GIT_HOST_CHANGE_REQUEST_LABEL, &[]);
        Words {
            label: t(cx, common::GIT_HOST_LABEL, &[]),
            noun: change_request.to_lowercase(),
            change_request,
        }
    }

    fn head(&self, commit: &CommitDetail, cx: &mut Context<Self>) -> AnyElement {
        let first = self
            .pane
            .session
            .read(cx)
            .change_requests
            .read(cx)
            .for_commit(&commit.sha)
            .and_then(<[_]>::first)
            .map(|r| (r.number, r.title.clone(), r.state.clone()));
        let mut head = pane_head().child(div().flex_1().min_w_0().truncate().child(mark(
            "meta-subject",
            div().child(text(commit.subject.clone())),
        )));
        if let Some((number, title, state)) = first {
            let words = self.words(cx);
            let params = [
                ("changeRequestNoun", Arg::from(words.noun.as_str())),
                ("number", number.to_string().into()),
                ("label", words.label.as_str().into()),
            ];
            let name = t(cx, git::CHANGE_REQUEST_OPEN_ARIA, &params);
            let summary = t(
                cx,
                git::CHANGE_REQUEST_SUMMARY_TOOLTIP,
                &[
                    ("number", number.to_string().into()),
                    ("title", title.into()),
                ],
            );
            let tip = tooltip_card(summary).row(
                t(cx, git::CHANGE_REQUEST_STATE_LABEL, &[]),
                change_request_state(&state, cx).0,
            );
            let view = cx.weak_entity();
            head = head.child(
                action_button("commit-meta-change-request-icon")
                    .icon("git-pull-request")
                    .size(ButtonSize::KiraIcon)
                    .name(name)
                    .tooltip(tip)
                    .on_press(move |_, cx| {
                        view.update(cx, |this, cx| this.open_change_request(number, cx))
                            .ok();
                    }),
            );
        }
        mark("detail-head", head).into_any_element()
    }

    fn identity(who: &CommitIdentity, suffix: Option<String>) -> AnyElement {
        let mut line = format!("{} <{}>", who.name, who.email);
        if let Some(suffix) = suffix {
            line = format!("{line} {suffix}");
        }
        mark(
            "meta-identity",
            div().text_color(colours::FG_MUTED.hsla()).child(text(line)),
        )
        .into_any_element()
    }

    fn body(&self, body: &str, cx: &mut Context<Self>) -> AnyElement {
        let mut column = div().flex().flex_col().gap(px(lengths::S_4));
        let mut link = 0usize;
        for paragraph in body.split("\n\n").map(str::trim).filter(|p| !p.is_empty()) {
            let mut lines = div().flex().flex_col();
            for line in paragraph.lines() {
                let found = links(line);
                if found.is_empty() {
                    lines = lines.child(div().child(text(line.to_owned())));
                    continue;
                }
                let mut row = div().flex().flex_wrap();
                let mut done = 0;
                for range in found {
                    if range.start > done {
                        row = row.child(text(line[done..range.start].to_owned()));
                    }
                    done = range.end;
                    let url = line[range].to_owned();
                    let open = url.clone();
                    link += 1;
                    row = row.child(
                        div()
                            .id(("meta-link", link))
                            .role(Role::Button)
                            .cursor_pointer()
                            .text_color(colours::INFO.hsla())
                            .hover(|s| s.underline())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(host) = this.pane.host(cx) {
                                    host.open_external_link(&open, cx);
                                }
                            }))
                            .child(text(url)),
                    );
                }
                if done < line.len() {
                    row = row.child(text(line[done..].to_owned()));
                }
                lines = lines.child(row);
            }
            column = column.child(lines);
        }
        mark("meta-body", column).into_any_element()
    }

    fn trailers(trailers: &[CommitTrailer]) -> AnyElement {
        let rows = trailers.iter().map(|trailer| {
            div()
                .flex()
                .gap(px(lengths::S_3))
                .child(
                    div()
                        .flex_none()
                        .text_color(colours::FG_MUTED.hsla())
                        .child(text(trailer.token.clone())),
                )
                .child(div().min_w_0().child(text(trailer.value.clone())))
        });
        mark("meta-trailers", div().flex().flex_col().children(rows)).into_any_element()
    }

    /// A term and its value, as the web's description list.
    fn term(name: String, value: impl IntoElement) -> AnyElement {
        let label = mark(
            "meta-term",
            div()
                .flex_none()
                .text_color(colours::FG_MUTED.hsla())
                .child(text(name.clone())),
        )
        .role(Role::Term, name);
        div()
            .flex()
            .items_start()
            .gap(px(lengths::S_3))
            .child(label)
            .child(div().flex_1().min_w_0().child(value))
            .into_any_element()
    }

    fn facts(&self, commit: &CommitDetail, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut rows = Vec::new();
        if !commit.decoration.is_empty() {
            let refs: Vec<DecorationRef> = commit
                .decoration
                .iter()
                .filter_map(DecorationRef::from_wire)
                .collect();
            if let Some(line) = ref_badges(&refs, &[], row_metrics(cx), |_, badge| badge, cx) {
                let name = t(cx, git::COMMON_REFS_LABEL, &[]);
                rows.push(Self::term(name, mark("meta-refs", div().child(line))));
            }
        }
        if let Some(signed) = signature(commit, cx) {
            let name = t(cx, git::COMMIT_SIGNATURE_LABEL, &[]);
            rows.push(Self::term(name, text(signed)));
        }
        let lookup = self
            .pane
            .session
            .read(cx)
            .change_requests
            .read(cx)
            .selected()
            .cloned();
        if let Some(value) = lookup.and_then(|lookup| self.change_requests(lookup, cx)) {
            rows.push(Self::term(self.words(cx).change_request, value));
        }
        rows
    }

    fn change_requests(
        &self,
        lookup: ChangeRequestLookup,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let words = self.words(cx);
        let muted = colours::FG_MUTED.hsla();
        match lookup.kind.as_str() {
            "disabled" => None,
            "unavailable" => {
                let reason = lookup
                    .status
                    .map(|status| status.reason)
                    .filter(|reason| !reason.is_empty())
                    .unwrap_or_else(|| {
                        let params = [("label", Arg::from(words.label.as_str()))];
                        t(cx, git::CHANGE_REQUEST_NO_ANSWER_HINT, &params)
                    });
                Some(
                    mark(
                        "change-request-unavailable",
                        div().text_color(muted).child(text(reason)),
                    )
                    .into_any_element(),
                )
            }
            _ if lookup.change_requests.is_empty() => {
                let params = [("changeRequestNoun", Arg::from(words.noun.as_str()))];
                let none = t(cx, git::COMMIT_NO_CHANGE_REQUEST_EMPTY, &params);
                Some(div().child(text(none)).into_any_element())
            }
            _ => {
                let rows = lookup.change_requests.into_iter().map(|request| {
                    let (state, variant) = change_request_state(&request.state, cx);
                    let number = request.number;
                    let view = cx.weak_entity();
                    div()
                        .flex()
                        .items_center()
                        .gap(px(lengths::S_2))
                        .child(
                            badge("meta-change-request-state")
                                .variant(variant)
                                .label(state),
                        )
                        .child(
                            action_button(format!("meta-change-request-{number}"))
                                .variant(ButtonVariant::Link)
                                .size(ButtonSize::Inline)
                                .label(format!("#{number} {}", request.title))
                                .on_press(move |_, cx| {
                                    view.update(cx, |this, cx| {
                                        this.open_change_request(number, cx)
                                    })
                                    .ok();
                                }),
                        )
                });
                Some(div().flex().flex_col().children(rows).into_any_element())
            }
        }
    }

    fn footer(&self, commit: &CommitDetail, cx: &mut Context<Self>) -> AnyElement {
        let more = if self.expanded {
            common::ACTION_SHOW_LESS_LABEL
        } else {
            common::ACTION_SHOW_MORE_LABEL
        };
        let view = cx.weak_entity();
        let toggle = action_button("meta-body-toggle")
            .variant(ButtonVariant::Link)
            .size(ButtonSize::Inline)
            .label(t(cx, more, &[]))
            .on_press(move |_, cx| {
                view.update(cx, |this, cx| {
                    this.expanded = !this.expanded;
                    cx.notify();
                })
                .ok();
            });
        let copy_tip = t(cx, git::COMMIT_COPY_SHA_TOOLTIP, &[]);
        let (view, sha) = (cx.weak_entity(), commit.sha.clone());
        let copy = action_button("commit-meta-sha")
            .size(ButtonSize::Inline)
            .content(
                div()
                    .flex()
                    .items_center()
                    .h(px(lengths::CONTROL_H_SM))
                    .px(px(lengths::S_2))
                    .rounded(px(lengths::RADIUS_SM))
                    .bg(colours::BG_INPUT.hsla())
                    .text_scale(TextSize::Sm)
                    .text_color(colours::FG_MUTED.hsla())
                    .font_family(cx.theme().mono_font_family.clone())
                    .font_weight(FontWeight::NORMAL)
                    .child(text(short_sha(&commit.sha).to_owned())),
            )
            .name(copy_tip.clone())
            .tooltip(tooltip_card(copy_tip))
            .on_press(move |_, cx| {
                view.update(cx, |this, cx| {
                    this.copy(sha.clone(), git::COPY_FULL_SHA_ANNOUNCE, cx)
                })
                .ok();
            });
        let seconds = commit.committer.timestamp;
        let age = format::age_compact(
            &self.pane.translator,
            seconds,
            Clock::now(cx).as_millisecond(),
        );
        let all = t(cx, git::COMMIT_OPEN_ALL_CHANGES_TOOLTIP, &[]);
        let view = cx.weak_entity();
        let open_all = action_button("open-all-changes-button")
            .icon("diff-multiple")
            .size(ButtonSize::KiraIcon)
            .name(all.clone())
            .tooltip(tooltip_card(all))
            .on_press(move |_, cx| {
                view.update(cx, |this, cx| this.open_all(cx)).ok();
            });
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(lengths::S_4))
            .px(px(lengths::S_5))
            .py(px(lengths::S_4))
            .child(toggle)
            .child(div().flex_1())
            .child(copy)
            .child(
                div()
                    .id("commit-age")
                    .text_scale(TextSize::Sm)
                    .text_color(colours::FG_MUTED.hsla())
                    .tooltip(kira_ui::overlay::tooltip(
                        format::absolute_utc(seconds),
                        Option::<SharedString>::None,
                    ))
                    .child(text(age)),
            )
            .child(open_all)
            .into_any_element()
    }

    fn meta(&self, commit: &CommitDetail, cx: &mut Context<Self>) -> AnyElement {
        let head = self.head(commit, cx);
        let mut inner = div()
            .id("commit-meta-scroll")
            .flex()
            .flex_col()
            .gap(px(lengths::S_2))
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .px(px(lengths::S_5));
        if self.expanded {
            inner = inner.py(px(lengths::S_3));
            if !commit.body.trim().is_empty() {
                inner = inner.child(self.body(&commit.body, cx));
            }
            inner = inner.child(Self::identity(&commit.author, None));
            if commit.author != commit.committer {
                let label = t(cx, git::COMMIT_COMMITTER_LABEL, &[]);
                inner = inner.child(Self::identity(&commit.committer, Some(label)));
            }
            if !commit.trailers.is_empty() {
                inner = inner.child(Self::trailers(&commit.trailers));
            }
            inner = inner.children(self.facts(commit, cx));
        }
        let footer = self.footer(commit, cx);
        mark(
            "commit-meta",
            div()
                .flex()
                .flex_col()
                .flex_none()
                .min_h_0()
                .overflow_hidden()
                .map(|el| {
                    if self.expanded {
                        el.max_h(gpui::relative(0.7))
                    } else {
                        el.max_h(gpui::relative(0.2))
                    }
                })
                .child(head)
                .child(
                    mark("commit-meta-scroll", inner.thumbs_of(&self.scroll)).scroll(&self.scroll),
                )
                .child(footer),
        )
        .into_any_element()
    }
}

/// What to say once a "Go to file" of `path` answers.
pub(crate) async fn went_to(
    go: impl Future<Output = Result<GoneTo, String>>,
    path: String,
    cx: &mut AsyncApp,
) -> String {
    let error = match go.await {
        Ok(GoneTo::Unavailable { reason }) => Some(reason),
        Ok(_) => None,
        Err(error) => Some(error),
    };
    cx.update(|cx| opened(&path, error, cx))
}

pub(crate) fn opened(path: &str, error: Option<String>, cx: &App) -> String {
    match error {
        None => t(cx, git::FILE_TREE_OPENED_ANNOUNCE, &[("path", path.into())]),
        Some(error) => t(
            cx,
            git::FILE_TREE_OPEN_ERROR_ERROR,
            &[("path", path.into()), ("error", error.into())],
        ),
    }
}

/// What "open all changes" came to.
pub(crate) fn opened_all(outcome: Result<usize, String>, cx: &App) -> String {
    match outcome {
        Ok(count) => t(
            cx,
            git::DETAIL_OPEN_ALL_ANNOUNCE,
            &[("count", Arg::Count(count as i64))],
        ),
        Err(error) => t(cx, git::DETAIL_OPEN_ALL_ERROR, &[("error", error.into())]),
    }
}

/// What an unsigned commit (`N`) shows: no row.
fn signature(commit: &CommitDetail, cx: &App) -> Option<String> {
    let status = commit.signature.status.as_str();
    let message = match status {
        "" | "N" => return None,
        "G" => Some(git::SIGNATURE_GOOD_STATUS),
        "B" => Some(git::SIGNATURE_BAD_STATUS),
        "U" => Some(git::SIGNATURE_UNKNOWN_VALIDITY_STATUS),
        "X" => Some(git::SIGNATURE_EXPIRED_SIGNATURE_STATUS),
        "Y" => Some(git::SIGNATURE_EXPIRED_KEY_STATUS),
        "R" => Some(git::SIGNATURE_REVOKED_KEY_STATUS),
        "E" => Some(git::SIGNATURE_UNCHECKABLE_STATUS),
        _ => None,
    };
    let said = message.map_or_else(|| status.to_owned(), |message| t(cx, message, &[]));
    if commit.signature.signer.is_empty() {
        return Some(said);
    }
    Some(t(
        cx,
        git::SIGNATURE_BY_SIGNER_STATUS,
        &[
            ("status", said.into()),
            ("signer", commit.signature.signer.as_str().into()),
        ],
    ))
}

/// The web addresses in a line, without the punctuation that ends the sentence around them.
fn links(line: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(at) = ["https://", "http://"]
        .iter()
        .filter_map(|scheme| line[from..].find(scheme))
        .min()
    {
        let start = from + at;
        let rest = &line[start..];
        let end = rest
            .find(|c: char| c.is_whitespace() || "<>\"'".contains(c))
            .unwrap_or(rest.len());
        let mut url = &rest[..end];
        while let Some(last) = url.chars().last() {
            let stray =
                ".,;:!?".contains(last) || (last == ')' && !url[..url.len() - 1].contains('('));
            if !stray {
                break;
            }
            url = &url[..url.len() - 1];
        }
        out.push(start..start + url.len());
        from = start + url.len().max(1);
    }
    out
}

impl FilePane for CommitPane {
    fn files(&self) -> &PaneFiles {
        &self.pane
    }

    fn open_file(&mut self, file: usize, pinned: bool, cx: &mut Context<Self>) {
        let Some(path) = self.pane.path(file, cx) else {
            return;
        };
        let Some((sha, parent)) = self.shown_commit(cx) else {
            return;
        };
        let Some(host) = self.pane.host(cx) else {
            return;
        };
        let open = host.open_in_editor(
            CommitFile {
                sha,
                path: path.clone(),
                parent_index: Some(parent),
                pinned,
                fallback_sha: None,
            },
            cx,
        );
        // A preview follows every arrow key, so only a failure is said.
        let task = cx.spawn(async move |_, cx| {
            let error = open.await.err()?;
            Some(cx.update(|cx| opened(&path, Some(error), cx)))
        });
        self.announce_after(task, cx);
    }

    fn file_row(&self, path: &str, cx: &mut Context<Self>) -> Option<MenuItem> {
        let view = cx.weak_entity();
        let entry = Entry::new(
            "goToFile",
            t(cx, common::GO_TO_FILE_LABEL, &[]),
            "go-to-file",
        );
        let path = path.to_owned();
        Some(MenuItem::item(entry, move |cx| {
            view.update(cx, |this, cx| this.go_to_file(path.clone(), cx))
                .ok();
        }))
    }

    fn set_parent(&mut self, at: usize, cx: &mut Context<Self>) {
        let detail = self.pane.session.read(cx).detail.clone();
        detail.update(cx, |detail, cx| detail.set_parent(at as i64, cx));
    }
}

impl Render for CommitPane {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let detail = self.pane.session.read(cx).detail.read(cx);
        let error = detail.error().map(str::to_owned);
        let commit = detail.detail().cloned();
        let selected = detail.sha().is_some();
        let failed = error.is_some();
        let mut pane = div().flex().flex_col().size_full().min_h_0();
        if let Some(error) = error {
            let params = [("error", Arg::from(error.as_str()))];
            let message = t(cx, git::DETAIL_LOAD_ERROR_ERROR, &params);
            pane = pane.child(
                div()
                    .id("detail-error")
                    .role(Role::Alert)
                    .p(px(lengths::S_4))
                    .text_color(colours::ERROR.hsla())
                    .child(text(message)),
            );
        }
        // The commit and its parent selector stay under an error, so another parent can be picked.
        pane = if let Some(commit) = commit {
            pane.child(self.meta(&commit, cx))
                .child(div().flex_1().min_h_0().child(self.pane.tree.clone()))
        } else if failed {
            pane
        } else if selected {
            pane.child(
                div()
                    .p(px(lengths::S_4))
                    .text_color(colours::FG_MUTED.hsla())
                    .child(text(t(cx, common::STATE_LOADING_LOADING, &[]))),
            )
        } else {
            let hint = t(cx, git::DETAIL_NO_SELECTION_EMPTY_HINT, &[]);
            pane.child(
                div()
                    .flex_1()
                    .min_h_0()
                    .child(empty_state(hint).icon("git-commit").fill(true)),
            )
        };
        mark("detail-pane", pane)
    }
}

#[cfg(test)]
mod tests {
    use super::links;

    #[test]
    fn a_link_stops_before_the_sentence_punctuation() {
        let line = "See (https://a.dev/x). And http://b.dev/y_(z), too";
        let found: Vec<&str> = links(line).into_iter().map(|r| &line[r]).collect();
        assert_eq!(found, ["https://a.dev/x", "http://b.dev/y_(z)"]);
    }
}
