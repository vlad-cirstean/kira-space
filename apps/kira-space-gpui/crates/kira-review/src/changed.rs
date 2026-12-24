//! The changed files of a commit, a stash or the working copy: filter, tree or flat, and the merge
//! parent the files are diffed against.

use std::collections::HashSet;
use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, IntoElement, ParentElement as _, Pixels,
    Point, Render, SharedString, Styled as _, Subscription, Window, div,
    prelude::FluentBuilder as _, px,
};
use gpui_component::input::{InputEvent, InputState};
use gpui_component::searchable_list::SearchableVec;
use gpui_component::select::{SelectEvent, SelectState};
use kira_core::text::{t, toggle_items};
use kira_core::view::panel_search::{PanelSearch, panel_search};
use kira_git_state::view_state::FileListMode;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, git};
use kira_ui::forms::{Choice, SelectSize, form_select, search_field, toggle_group};
use kira_ui::list::{ListHandle, ListRow};
use kira_ui::mark::mark;
use kira_ui::tokens::lengths;
use kira_wire::porcelain::{FileChange, FileChangeKind};

use crate::model::{self, Row};
use crate::tree::{FileRows, Item, Kind, Status, Tone, TreeEvent, file_rows};

#[derive(Clone, Copy, Debug)]
pub enum FilesEvent {
    /// `file` indexes the files set last.
    Open {
        file: usize,
        pinned: bool,
    },
    Menu {
        file: usize,
        at: Point<Pixels>,
    },
    Mode(FileListMode),
    /// The merge parent picked, by index.
    Parent(usize),
}

type Parents = SelectState<SearchableVec<Choice>>;

pub struct ChangedFiles {
    files: Rc<[FileChange]>,
    mode: FileListMode,
    filter: Entity<InputState>,
    selected: Option<SharedString>,
    collapsed: HashSet<String>,
    rows: Rc<[Row]>,
    /// One per row, kept so a draw costs the rows in view only.
    list_rows: Rc<Vec<ListRow>>,
    selected_at: Option<usize>,
    list: ListHandle,
    parents: Vec<SharedString>,
    parent: Entity<Parents>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<FilesEvent> for ChangedFiles {}

impl ChangedFiles {
    pub fn new(mode: FileListMode, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let placeholder = t(cx, git::FILE_TREE_FILTER_PLACEHOLDER, &[]);
        let filter = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let parent =
            cx.new(|cx| SelectState::new(SearchableVec::new(Vec::new()), None, window, cx));
        let subscriptions = vec![
            cx.subscribe(&filter, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.rebuild(cx);
                }
            }),
            cx.subscribe(
                &parent,
                |this, parent, _: &SelectEvent<SearchableVec<Choice>>, cx| {
                    let picked = parent.read(cx).selected_value().cloned();
                    if let Some(at) =
                        picked.and_then(|label| this.parents.iter().position(|p| *p == label))
                    {
                        cx.emit(FilesEvent::Parent(at));
                    }
                },
            ),
        ];
        Self {
            files: Rc::from([]),
            mode,
            filter,
            selected: None,
            collapsed: HashSet::new(),
            rows: Rc::from([]),
            list_rows: Rc::default(),
            selected_at: None,
            list: ListHandle::new(),
            parents: Vec::new(),
            parent,
            _subscriptions: subscriptions,
        }
    }

    pub fn file(&self, at: usize) -> Option<&FileChange> {
        self.files.get(at)
    }

    /// Another commit's files: the selection, the folds and the filter start over.
    pub fn reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.selected = None;
        self.collapsed.clear();
        self.filter
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.set_files(&[], cx);
    }

    pub fn set_files(&mut self, files: &[FileChange], cx: &mut Context<Self>) {
        if *self.files != *files {
            self.files = files.into();
            self.rebuild(cx);
        }
    }

    /// The labels of a merge's parents; a single parent shows no selector.
    pub fn set_parents(
        &mut self,
        labels: Vec<SharedString>,
        current: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let label = labels.get(current).cloned();
        if self.parents == labels && self.parent.read(cx).selected_value() == label.as_ref() {
            return;
        }
        let items: Vec<Choice> = labels.iter().cloned().map(Choice).collect();
        self.parents = labels;
        self.parent.update(cx, |state, cx| {
            state.set_items(SearchableVec::new(items), window, cx);
            if let Some(label) = label {
                state.set_selected_value(&label, window, cx);
            }
        });
        cx.notify();
    }

    fn rebuild(&mut self, cx: &mut Context<Self>) {
        let shown = model::filtered(&self.files, &self.filter.read(cx).value());
        self.rows = match self.mode {
            FileListMode::Flat => model::flat_rows(&self.files, &shown),
            FileListMode::Tree => model::tree_rows(&self.files, &shown, &self.collapsed),
        }
        .into();
        self.list_rows = Rc::new(self.rows.iter().map(|row| self.list_row(row)).collect());
        self.locate_selected();
        cx.notify();
    }

    fn list_row(&self, row: &Row) -> ListRow {
        // No label: a typed key goes to the filter, not to the list's type-ahead.
        let mut out = ListRow::new(self.path(row).to_owned(), "file-tree-row");
        out.depth = row.depth();
        if let Row::Dir { expanded, .. } = row {
            out.has_children = true;
            out.expanded = *expanded;
        }
        out
    }

    fn locate_selected(&mut self) {
        self.selected_at = self
            .selected
            .as_ref()
            .and_then(|path| self.rows.iter().position(|r| self.path(r) == path.as_ref()));
    }

    fn path<'a>(&'a self, row: &'a Row) -> &'a str {
        match row {
            Row::Dir { path, .. } => path,
            Row::File { file, .. } => &self.files[*file].path,
        }
    }

    fn on_tree(&mut self, event: TreeEvent, cx: &mut Context<Self>) {
        let (TreeEvent::Select(at)
        | TreeEvent::Toggle(at, _)
        | TreeEvent::Open(at)
        | TreeEvent::Menu(at, _)) = event;
        let Some(row) = self.rows.get(at).cloned() else {
            return;
        };
        let path: SharedString = self.path(&row).to_owned().into();
        match (event, row) {
            (TreeEvent::Toggle(_, open), Row::Dir { path, .. }) => {
                if open {
                    self.collapsed.remove(&path);
                } else {
                    self.collapsed.insert(path);
                }
                self.rebuild(cx);
            }
            (TreeEvent::Select(_), row) => {
                self.selected = Some(path);
                self.locate_selected();
                if let Row::File { file, .. } = row {
                    cx.emit(FilesEvent::Open {
                        file,
                        pinned: false,
                    });
                }
                cx.notify();
            }
            (TreeEvent::Open(_), Row::File { file, .. }) => {
                cx.emit(FilesEvent::Open { file, pinned: true });
            }
            (TreeEvent::Menu(_, point), Row::File { file, .. }) => {
                self.selected = Some(path);
                self.locate_selected();
                cx.emit(FilesEvent::Menu { file, at: point });
                cx.notify();
            }
            _ => {}
        }
    }

    fn set_mode(&mut self, mode: FileListMode, cx: &mut Context<Self>) {
        if self.mode != mode {
            self.mode = mode;
            self.rebuild(cx);
            cx.emit(FilesEvent::Mode(mode));
        }
    }

    fn toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let weak = cx.weak_entity();
        let mut items = toggle_items(
            &[
                ("tree", git::FILE_TREE_LIST_TREE_TOOLTIP),
                ("flat", git::FILE_TREE_LIST_FLAT_TOOLTIP),
            ],
            cx,
        );
        for (item, name) in items.iter_mut().zip(["list-tree", "list-flat"]) {
            item.icon = Some(name.into());
        }
        let selected = SharedString::from(match self.mode {
            FileListMode::Tree => "tree",
            FileListMode::Flat => "flat",
        });
        let filter_label = t(cx, git::FILE_TREE_FILTER_PLACEHOLDER, &[]);
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(lengths::S_2))
            .p(px(lengths::S_2))
            .when(self.parents.len() > 1, |el| {
                el.child(form_select(
                    "file-tree-parent",
                    &self.parent,
                    t(cx, git::FILE_TREE_DIFF_AGAINST_LABEL, &[]),
                    SelectSize::Kira,
                    false,
                    false,
                    &self.parents,
                ))
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(lengths::S_2))
                    .child(div().flex_1().min_w_0().child(search_field(
                        "file-filter",
                        &self.filter,
                        filter_label,
                        t(cx, common::ACTION_CLEAR_LABEL, &[]),
                    )))
                    .child(
                        toggle_group("file-tree-mode", items, vec![selected]).on_change(
                            move |values, _, cx| {
                                let mode = if values.iter().any(|v| v == "flat") {
                                    FileListMode::Flat
                                } else {
                                    FileListMode::Tree
                                };
                                weak.update(cx, |this, cx| this.set_mode(mode, cx)).ok();
                            },
                        ),
                    ),
            )
    }
}

fn status(change: &FileChange, cx: &App) -> Status {
    let kinds = [
        (FileChangeKind::ADDED, "A", Tone::Added),
        (FileChangeKind::DELETED, "D", Tone::Removed),
        (FileChangeKind::RENAMED, "R", Tone::Added),
        (FileChangeKind::COPIED, "C", Tone::Added),
        (FileChangeKind::TYPE_CHANGED, "T", Tone::Changed),
        (FileChangeKind::UNMERGED, "U", Tone::Removed),
    ];
    let (letter, tone) = kinds
        .into_iter()
        .find(|(kind, ..)| *kind == change.kind)
        .map_or(("M", Tone::Changed), |(_, letter, tone)| (letter, tone));
    let tip = match &change.original_path {
        None => change.path.clone(),
        Some(from) => {
            let mut tip = t(
                cx,
                git::FILE_TREE_RENAMED_TOOLTIP,
                &[
                    ("from", from.as_str().into()),
                    ("to", change.path.as_str().into()),
                ],
            );
            if let Some(percent) = change.similarity {
                let similar = t(
                    cx,
                    git::FILE_TREE_SIMILAR_TOOLTIP,
                    &[("percent", Arg::Count(percent))],
                );
                tip = format!("{tip}\n{similar}");
            }
            tip
        }
    };
    Status {
        letter,
        tone,
        tip: tip.into(),
    }
}

fn item(files: &[FileChange], row: &Row, flat: bool, cx: &App) -> Item {
    match row {
        Row::Dir {
            name,
            path,
            depth,
            expanded,
            files,
        } => Item {
            path: path.clone().into(),
            name: name.clone().into(),
            depth: *depth,
            kind: Kind::Dir {
                expanded: *expanded,
                files: Some(
                    t(
                        cx,
                        common::FILE_COUNT_LABEL,
                        &[("count", Arg::Count(*files as i64))],
                    )
                    .into(),
                ),
            },
        },
        Row::File { file, depth } => {
            let change = &files[*file];
            let renamed = model::rename_display(change);
            let dir = model::dir_name(&change.path);
            let (from, name) = match &renamed {
                Some((from, to)) => (Some(from.clone()), to.clone()),
                None => (None, model::base_name(&change.path).to_owned()),
            };
            Item {
                path: change.path.clone().into(),
                name: name.into(),
                depth: *depth,
                kind: Kind::File {
                    from: from.map(SharedString::from),
                    dir: (flat && renamed.is_none() && !dir.is_empty())
                        .then(|| dir.to_owned().into()),
                    status: Some(status(change, cx)),
                },
            }
        }
    }
}

impl PanelSearch for ChangedFiles {
    fn search_input(&self) -> &Entity<InputState> {
        &self.filter
    }

    fn show_field(&mut self, _: &mut Context<Self>) -> bool {
        true
    }
}

impl Render for ChangedFiles {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let flat = self.mode == FileListMode::Flat;
        let (files, rows) = (self.files.clone(), self.rows.clone());
        let label = if flat {
            git::FILE_TREE_LIST_ARIA
        } else {
            git::FILE_TREE_TREE_ARIA
        };
        let weak = cx.weak_entity();
        let list = file_rows(
            FileRows {
                testid: "file-tree".into(),
                label: t(cx, label, &[]).into(),
                tree: !flat,
                rows: self.list_rows.clone(),
                item: Rc::new(move |at, cx| item(&files, &rows[at], flat, cx)),
                selected: self.selected_at,
                handle: self.list.clone(),
            },
            Rc::new(move |event, _, cx| {
                weak.update(cx, |this, cx| this.on_tree(event, cx)).ok();
            }),
        );
        let root = div().flex().flex_col().size_full().min_h_0();
        mark(
            "file-tree",
            panel_search(root, cx).child(self.toolbar(cx)).child(list),
        )
    }
}
