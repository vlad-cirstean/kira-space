//! "Filters": which object types and objects the project tree shows, over what it has cached.

use kira_ui::Height;
use kira_ui::IconSize;
use kira_ui::KiraStyle as _;
use kira_ui::Space;
use kira_ui::controls::clipped_medium;
use kira_ui::overlay::DelayedTooltip as _;
use std::cell::OnceCell;
use std::collections::{BTreeMap, HashSet};
use std::ops::Range;
use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, AppContext as _, Context, Entity, FontWeight, HighlightStyle,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, ScrollHandle, SharedString,
    Styled as _, Subscription, Toggled, Window, div,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::behaviour::action::{AsyncAction, held};
use kira_core::behaviour::capped::CappedList;
use kira_core::dialogs::confirm::Tone;
use kira_core::text::t;
use kira_core::view::dialog_host::{framed, primary_button, submits};
use kira_i18n::messages::catalog::{common, studio, workbench};
use kira_query::client;
use kira_studio::Connections;
use kira_studio::tree::Tree;
use kira_ui::controls::{
    AlertVariant, ButtonSize, ButtonVariant, InlineKind, action_button, alert, error_alert, hint,
    inline_state, muted, muted_sm,
};
use kira_ui::forms::{InputSize, search_field, section_heading};
use kira_ui::list::{list_box, list_row};
use kira_ui::overlay::{DialogSize, tooltip};
use kira_ui::tree::twisty_button;
use kira_wire::bridge::{
    FILTERS_SERVICE_LIST, FILTERS_SERVICE_REPLACE, FiltersListArgs, FiltersReplaceArgs,
};
use kira_wire::model::TreeVisibility;

use crate::dialogs::{Dialogs, Layered, guarded};
use crate::filter_tree::{Blocked, Check, NodeRow, Source, toggle_kind, toggle_node};
use crate::paint::{colours, icon, mark, text};
use crate::row::group_label;

/// Object rows drawn at a time.
const STEP: usize = 500;

fn count(value: usize) -> String {
    value.to_string()
}

const SHOWN: &str = "\u{1}";
const TOTAL: &str = "\u{2}";

/// `marked` with each marker replaced by its count, and the bold ranges over the counts.
fn bolded(marked: &str, counts: &[(&str, usize)]) -> (String, Vec<(Range<usize>, HighlightStyle)>) {
    let bold = HighlightStyle {
        font_weight: Some(FontWeight::BOLD),
        ..HighlightStyle::default()
    };
    let mut at: Vec<_> = counts
        .iter()
        .filter_map(|&(marker, value)| Some((marked.find(marker)?, marker, value)))
        .collect();
    at.sort_unstable_by_key(|&(from, ..)| from);
    let (mut out, mut ranges, mut done) = (String::new(), Vec::new(), 0);
    for (from, marker, value) in at {
        out.push_str(&marked[done..from]);
        let start = out.len();
        out.push_str(&count(value));
        ranges.push((start..out.len(), bold));
        done = from + marker.len();
    }
    out.push_str(&marked[done..]);
    (out, ranges)
}

/// The sets compare without their order.
fn same(a: &TreeVisibility, b: &TreeVisibility) -> bool {
    let sorted = |v: &[String]| {
        let mut out = v.to_vec();
        out.sort();
        out
    };
    sorted(&a.hidden_kinds) == sorted(&b.hidden_kinds)
        && sorted(&a.hidden_paths) == sorted(&b.hidden_paths)
}

fn nothing() -> TreeVisibility {
    TreeVisibility {
        hidden_kinds: Vec::new(),
        hidden_paths: Vec::new(),
    }
}

/// The paths of every ancestor of `path`.
fn ancestors(path: &str) -> HashSet<String> {
    path.match_indices('/')
        .map(|(at, _)| path[..at].to_owned())
        .collect()
}

/// What the tree, the draft, the name filter and the open rows give; built once per change.
struct Derived {
    kinds: BTreeMap<String, usize>,
    rows: Vec<NodeRow>,
    preview: (usize, usize),
}

pub(crate) struct FiltersDialog {
    dialogs: Entity<Dialogs>,
    connections: Entity<Connections>,
    tree: Entity<Tree>,
    id: String,
    /// The row the dialog was opened on, scrolled to once the set is loaded.
    reveal: Option<String>,
    draft: TreeVisibility,
    baseline: TreeVisibility,
    loaded: bool,
    expanded: HashSet<String>,
    name: Entity<InputState>,
    capped: CappedList,
    scroll: ScrollHandle,
    load: AsyncAction,
    save: AsyncAction,
    derived: OnceCell<Rc<Derived>>,
    top: bool,
    _subscriptions: Vec<Subscription>,
}

impl FiltersDialog {
    pub(crate) fn new(
        dialogs: Entity<Dialogs>,
        id: String,
        path: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let connections = Connections::shared(cx);
        let tree = Tree::shared(cx);
        let placeholder = t(
            cx,
            studio::PROJECT_FILTERS_DIALOG_NAME_FILTER_PLACEHOLDER,
            &[],
        );
        let name = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let subscriptions = vec![
            cx.observe(&connections, |this: &mut Self, _, cx| this.stale(cx)),
            cx.observe(&tree, |this: &mut Self, _, cx| this.stale(cx)),
            cx.subscribe(&name, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.capped.reset();
                    this.stale(cx);
                }
            }),
        ];
        let mut view = Self {
            dialogs,
            connections,
            tree,
            expanded: ancestors(&path),
            reveal: (!path.is_empty()).then_some(path),
            id,
            draft: nothing(),
            baseline: nothing(),
            loaded: false,
            name,
            capped: CappedList::new(STEP),
            scroll: ScrollHandle::new(),
            load: AsyncAction::default(),
            save: AsyncAction::default(),
            derived: OnceCell::new(),
            top: true,
            _subscriptions: subscriptions,
        };
        view.read_set(cx);
        view
    }

    /// Saving replaces the whole set, so the draft starts from the stored one.
    fn read_set(&mut self, cx: &mut Context<Self>) {
        if let Some(stored) = self.tree.read(cx).visibility(&self.id).cloned() {
            return self.seed(stored, cx);
        }
        let args = FiltersListArgs {
            connection_id: self.id.clone(),
        };
        self.load.run(
            cx,
            |this| &mut this.load,
            |cx| client::call(FILTERS_SERVICE_LIST, (args,), cx).wait(),
            |stored, this, cx| {
                let id = this.id.clone();
                this.tree.update(cx, |tree, cx| {
                    tree.apply_visibility(&id, stored.clone(), cx)
                });
                this.seed(stored, cx);
            },
        );
    }

    fn seed(&mut self, stored: TreeVisibility, cx: &mut Context<Self>) {
        self.draft = stored.clone();
        self.baseline = stored;
        self.loaded = true;
        self.stale(cx);
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        if !self.loaded || self.load.error().is_some() || self.save.pending() {
            return;
        }
        let args = FiltersReplaceArgs {
            connection_id: self.id.clone(),
            visibility: self.draft.clone(),
        };
        let (id, tree) = (self.id.clone(), self.tree.clone());
        self.save.run(
            cx,
            |this| &mut this.save,
            |cx| {
                let call = client::call(FILTERS_SERVICE_REPLACE, (args,), cx);
                held(cx, call.wait(), move |result, cx| {
                    if let Ok(saved) = result {
                        tree.update(cx, |tree, cx| tree.apply_visibility(&id, saved.clone(), cx));
                    }
                })
            },
            |_, this, cx| this.close(cx),
        );
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        self.dialogs.update(cx, |d, cx| d.close_filters(cx));
    }

    fn edit(&mut self, change: impl FnOnce(&mut TreeVisibility), cx: &mut Context<Self>) {
        if self.loaded {
            change(&mut self.draft);
            self.stale(cx);
        }
    }

    fn stale(&mut self, cx: &mut Context<Self>) {
        self.derived.take();
        cx.notify();
    }

    fn derived(&self, cx: &Context<Self>) -> Rc<Derived> {
        self.derived
            .get_or_init(|| {
                let source = self.source(cx);
                let query = self.name.read(cx).value();
                Rc::new(Derived {
                    kinds: source.kinds(),
                    rows: source.rows(&self.draft, &self.expanded, &query),
                    preview: source.preview(&self.draft),
                })
            })
            .clone()
    }

    fn engine(&self, cx: &Context<Self>) -> String {
        self.connections
            .read(cx)
            .record(&self.id)
            .map(|r| r.kind.clone())
            .unwrap_or_default()
    }

    fn source<'a>(&'a self, cx: &'a Context<Self>) -> Source<'a> {
        Source {
            tree: self.tree.read(cx),
            connection_id: &self.id,
            key_browser: self.connections.read(cx).has_cap(&self.id, "keyBrowser"),
        }
    }

    fn heading(
        &self,
        testid: &'static str,
        label: String,
        cx: &mut Context<Self>,
        all: impl Fn(&mut Self, bool, &mut Context<Self>) + 'static,
    ) -> AnyElement {
        let all = std::rc::Rc::new(all);
        let button = |on: bool, cx: &mut Context<Self>| {
            let all = all.clone();
            let press = cx.listener(move |this, _: &(), _, cx| all(this, on, cx));
            let (id, message) = if on {
                (format!("{testid}-all"), common::STATE_ALL_OPTION)
            } else {
                (format!("{testid}-none"), common::STATE_NONE_OPTION)
            };
            action_button(id)
                .label(t(cx, message, &[]))
                .variant(ButtonVariant::Link)
                .size(ButtonSize::Inline)
                .on_press(move |window, cx| press(&(), window, cx))
        };
        let (on, off) = (button(true, cx), button(false, cx));
        section_heading(label)
            .action(on)
            .action(off)
            .into_any_element()
    }

    fn empty(cx: &Context<Self>) -> AnyElement {
        let words = t(cx, studio::PROJECT_FILTERS_DIALOG_CACHE_EMPTY, &[]);
        inline_state(InlineKind::Empty)
            .child(text(words))
            .into_any_element()
    }

    fn kinds(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let engine = self.engine(cx);
        let derived = self.derived(cx);
        let kinds = &derived.kinds;
        let names: Vec<String> = kinds.keys().cloned().collect();
        let heading = self.heading(
            "filter-kinds",
            t(cx, studio::PROJECT_FILTERS_DIALOG_KINDS_HEADING_LABEL, &[]),
            cx,
            move |this, on, cx| {
                let names = names.clone();
                this.edit(|v| v.hidden_kinds = if on { Vec::new() } else { names }, cx);
            },
        );
        let mut list = list_box("filter-kinds", Height::ListMd).filled();
        if kinds.is_empty() {
            list = list.child(Self::empty(cx));
        }
        for (kind, &found) in kinds {
            let on = !self.draft.hidden_kinds.contains(kind);
            let label = group_label(kind, &engine, cx);
            let this = cx.entity().downgrade();
            let held = kind.clone();
            let state = if on { Toggled::True } else { Toggled::False };
            let row = list_row(format!("filter-kind-row-{kind}"), label.clone())
                .height(Height::ControlLg)
                .inset(Space::S0)
                .body(clipped_medium(label.clone()))
                .check(state, move |_, _, cx| {
                    this.update(cx, |this, cx| this.edit(|v| toggle_kind(v, &held), cx))
                        .ok();
                })
                .meta(muted_sm(count(found)))
                .data("check", if on { "on" } else { "off" });
            list = list.child(row);
        }
        vec![heading, mark("filter-kind-list", list).into_any_element()]
    }

    fn twisty(&self, row: &NodeRow, cx: &mut Context<Self>) -> AnyElement {
        if !row.has_children {
            return div().flex_none().square(Height::Inline).into_any_element();
        }
        let open = self.expanded.contains(&row.path);
        let path = row.path.clone();
        let this = cx.entity().downgrade();
        let (name, label) = if open {
            ("chevron-down", common::ACTION_COLLAPSE_LABEL)
        } else {
            ("chevron-right", common::ACTION_EXPAND_LABEL)
        };
        twisty_button(
            "tree-twisty",
            format!("filter-twisty:{}", row.path),
            t(cx, label, &[]).into(),
            icon(name).sized(IconSize::Sm).into_any_element(),
            move |_, cx| {
                this.update(cx, |this, cx| {
                    if !this.expanded.remove(&path) {
                        this.expanded.insert(path.clone());
                    }
                    this.stale(cx);
                })
                .ok();
            },
        )
    }

    fn object(&self, row: &NodeRow, engine: &str, cx: &mut Context<Self>) -> AnyElement {
        let reason = row.blocked.as_ref().map(|blocked| match blocked {
            Blocked::Kind => t(
                cx,
                studio::PROJECT_FILTERS_DIALOG_REASON_KIND_HIDDEN_TOOLTIP,
                &[("label", group_label(&row.kind, engine, cx).into())],
            ),
            Blocked::Ancestor(name) => t(
                cx,
                studio::PROJECT_FILTERS_DIALOG_REASON_ANCESTOR_HIDDEN_TOOLTIP,
                &[("name", name.clone().into())],
            ),
        });
        let this = cx.entity().downgrade();
        let (path, state) = (row.path.clone(), row.state);
        let checked = match state {
            Check::On => Toggled::True,
            Check::Off => Toggled::False,
            Check::Partial => Toggled::Mixed,
        };
        let disabled = reason.is_some();
        let label = div()
            .id(SharedString::from(format!("filter-label:{}", row.path)))
            .flex()
            .min_w_0()
            .when_some(reason, |el, reason| {
                el.delayed_tooltip(tooltip(reason, None))
            })
            .child(
                clipped_medium(row.name.clone())
                    .id(SharedString::from(format!("filter-name:{}", row.path)))
                    .flex_1()
                    .min_w_0(),
            );
        let indent = div().flex_none().w(Height::Inline.px() * row.depth as f32);
        let line = list_row("filter-object-row", row.name.clone())
            .focus_key(format!("filter-object-row:{}", row.path))
            .height(Height::ControlLg)
            .inset(Space::S0)
            .disabled(disabled)
            .check(checked, move |_, _, cx| {
                this.update(cx, |this, cx| {
                    this.edit(|v| toggle_node(v, &path, state), cx)
                })
                .ok();
            })
            .before_check(div().flex().child(indent).child(self.twisty(row, cx)))
            .body(mark("object-checkbox-label", label))
            .data("path", row.path.clone())
            .data("check", state.name());
        if row.has_children {
            line.meta(muted(count(row.child_count)))
        } else {
            line
        }
        .into_any_element()
    }

    fn objects(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let engine = self.engine(cx);
        let derived = self.derived(cx);
        let rows = &derived.rows;
        if self.loaded
            && let Some(path) = self.reveal.take()
            && let Some(at) = rows.iter().position(|r| r.path == path)
        {
            self.scroll.scroll_to_item(at);
        }
        let targets = derived.clone();
        // All and None act on the listed rows only, so under a name filter on the matches.
        let heading = self.heading(
            "filter-objects",
            t(
                cx,
                studio::PROJECT_FILTERS_DIALOG_OBJECTS_HEADING_LABEL,
                &[],
            ),
            cx,
            move |this, on, cx| {
                let targets = targets.clone();
                this.edit(
                    |v| {
                        for row in &targets.rows {
                            let done = if on { Check::On } else { Check::Off };
                            if row.state != done && row.blocked.is_none() {
                                let from = if on { Check::Off } else { Check::On };
                                toggle_node(v, &row.path, from);
                            }
                        }
                    },
                    cx,
                );
            },
        );
        let mut list = list_box("filter-objects", Height::ListMd)
            .filled()
            .track_scroll(&self.scroll);
        for row in self.capped.visible(rows) {
            list = list.child(self.object(row, &engine, cx));
        }
        if rows.is_empty() {
            list = list.child(Self::empty(cx));
        }
        let hidden = self.capped.hidden(rows.len());
        if hidden > 0 {
            let more = cx.listener(|this, _: &(), _, cx| {
                this.capped.show_more();
                cx.notify();
            });
            let label = t(
                cx,
                workbench::SHOW_MORE_REMAINING_LABEL,
                &[("count", count(hidden).into())],
            );
            list = list.child(
                action_button("filter-object-show-more")
                    .label(label)
                    .variant(ButtonVariant::Link)
                    .on_press(move |window, cx| more(&(), window, cx)),
            );
        }
        vec![
            heading,
            search_field(
                "filter-name-input",
                &self.name,
                t(
                    cx,
                    studio::PROJECT_FILTERS_DIALOG_NAME_FILTER_PLACEHOLDER,
                    &[],
                ),
                t(cx, common::ACTION_CLEAR_SEARCH_LABEL, &[]),
            )
            .size(InputSize::KiraLg)
            .into_any_element(),
            mark("filter-object-list", list)
                .scroll(&self.scroll)
                .into_any_element(),
        ]
    }
}

impl Layered for FiltersDialog {
    fn top(&mut self) -> &mut bool {
        &mut self.top
    }
}

impl Render for FiltersDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let name = self
            .connections
            .read(cx)
            .record(&self.id)
            .map(|r| r.name.clone())
            .unwrap_or_default();
        let title = if name.is_empty() {
            t(cx, studio::PROJECT_FILTERS_DIALOG_DIALOG_TITLE, &[])
        } else {
            t(
                cx,
                studio::PROJECT_FILTERS_DIALOG_DIALOG_NAMED_TITLE,
                &[("connectionName", name.clone().into())],
            )
        };
        let kinds = self.kinds(cx);
        let objects = self.objects(cx);
        let (shown, total) = self.derived(cx).preview;
        // Filled with markers first, so each count is found wherever the sentence puts it.
        let marked = t(
            cx,
            studio::PROJECT_FILTERS_DIALOG_PREVIEW_BODY,
            &[("shown", SHOWN.into()), ("total", TOTAL.into())],
        );
        let (preview, counts) = bolded(&marked, &[(SHOWN, shown), (TOTAL, total)]);
        let failed = self.load.error().is_some();
        let error = if failed {
            Some(t(cx, studio::PROJECT_FILTERS_DIALOG_LOAD_FAILED_ERROR, &[]))
        } else {
            self.save.error().map(str::to_owned)
        };
        let save = cx.listener(|this, _: &(), _, cx| this.submit(cx));
        let view = framed("filters-dialog", title, cx);
        let mut view = guarded(view, Self::close, cx)
            .size(DialogSize::Lg)
            .top(self.top)
            .dirty(!same(&self.draft, &self.baseline))
            .close_testid("filters-dialog-close")
            .description(muted_sm(t(
                cx,
                studio::PROJECT_FILTERS_DIALOG_INTRO_BODY,
                &[],
            )));
        for section in [kinds, objects] {
            view = view.body(div().flex().flex_col().gap_by(Space::S1).children(section));
        }
        view = view
            .body(mark(
                "filters-preview",
                alert(AlertVariant::Info).child(text(preview).highlights(counts)),
            ))
            .body(mark(
                "cached-note",
                hint(t(cx, studio::PROJECT_FILTERS_DIALOG_CACHED_NOTE_HINT, &[])),
            ));
        for error in error_alert("filters-error", error) {
            view = view.body(error);
        }
        let scope = t(
            cx,
            studio::PROJECT_CONNECTION_SCOPE_HINT,
            &[("connectionName", name.clone().into())],
        );
        // The connection's name is data text, as the web's `font-data` span.
        let at = scope.find(&name).filter(|_| !name.is_empty());
        let scope = text(scope).data_ranges(at.map(|at| at..at + name.len()));
        let view = view
            .footer(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(colours::FG_MUTED.hsla())
                    .child(scope),
            )
            .footer(
                primary_button(
                    "filters-save",
                    t(cx, common::ACTION_SAVE_LABEL, &[]),
                    Tone::Primary,
                )
                .disabled(failed)
                .pending(self.load.pending() || self.save.pending())
                .on_press(move |window, cx| save(&(), window, cx)),
            );
        submits(view, |this: &mut Self, _, cx| this.submit(cx), cx)
    }
}
