//! The menu of a repository or worktree row, which the tree chords run too.

use std::rc::Rc;

use gpui::{App, Context, SharedString, WeakEntity, WindowId};
use kira_core::announce;
use kira_core::dialogs::context_menu::{Entry, MenuItem, RadioOption, RadioRow};
use kira_core::shortcuts::ShortcutId;
use kira_core::tabs::repo::OpenTerminal;
use kira_core::text::t;
use kira_core::view::hue;
use kira_i18n::messages::catalog::{common, space};

use super::RepoList;
use crate::repo_rows::Item;
use crate::start::show_repos;

impl RepoList {
    /// The menu of the row, which its chords run too.
    pub(super) fn items_of(
        &self,
        key: &str,
        window: WindowId,
        cx: &mut Context<Self>,
    ) -> Vec<MenuItem> {
        let view = cx.weak_entity();
        let mut items = Vec::new();
        match self.item(key) {
            Some(Item::Repo(id)) => {
                let Some(repo) = self.repos.read(cx).record(id) else {
                    return items;
                };
                let (id, root, color, hidden) = (
                    repo.id.clone(),
                    repo.root.clone(),
                    repo.color.clone(),
                    repo.hidden,
                );
                let name = repo.name.clone();
                items.push(menu_item(
                    Entry::new(
                        "open",
                        t(cx, common::ACTION_OPEN_LABEL, &[]),
                        "folder-opened",
                    ),
                    Some(ShortcutId::TreeOpen),
                    act(&view, {
                        let id = id.clone();
                        move |this, cx| this.open_repo(&id, cx)
                    }),
                ));
                items.push(copy_path(&root, cx));
                items.push(self.open_terminal(id.clone(), root, cx));
                items.push(self.configure(id.clone(), cx));
                items.push(colour_menu(&view, &id, &color, cx));
                let (key, label, glyph) = if hidden {
                    ("show", common::ACTION_SHOW_LABEL, "eye")
                } else {
                    ("hide", common::ACTION_HIDE_LABEL, "eye-closed")
                };
                items.push(menu_item(
                    Entry::new(key, t(cx, label, &[]), glyph),
                    None,
                    {
                        let id = id.clone();
                        act(&view, move |this, cx| {
                            this.set_hidden(id.clone(), !hidden, window, cx)
                        })
                    },
                ));
                items.push(MenuItem::Separator);
                let rename = {
                    let id = id.clone();
                    act(&view, move |this, cx| {
                        this.renaming = Some((id.clone(), None));
                        cx.notify();
                    })
                };
                self.record_items(&mut items, id, name, rename, window, cx);
            }
            Some(Item::Worktree { repo, path, .. }) => {
                let (repo, path) = (repo.clone(), path.clone());
                items.push(self.open_terminal(repo, path.clone(), cx));
                items.push(copy_path(&path, cx));
                let record = self.repos.read(cx).record_for_path(&path);
                if let Some((id, name)) = record.map(|r| (r.id.clone(), r.name.clone())) {
                    items.push(MenuItem::Separator);
                    let rename = {
                        let (id, name) = (id.clone(), name.clone());
                        let handle = cx.active_window();
                        let view = view.clone();
                        Rc::new(move |cx: &mut App| {
                            let Some(window) = handle else { return };
                            let (view, id, name) = (view.clone(), id.clone(), name.clone());
                            window
                                .update(cx, |_, window, cx| {
                                    view.update(cx, |this, cx| {
                                        this.prompt_name(id, name, window, cx);
                                    })
                                    .ok();
                                })
                                .ok();
                        }) as Run
                    };
                    self.record_items(&mut items, id, name, rename, window, cx);
                }
            }
            _ => {}
        }
        items
    }

    fn configure(&self, repo: String, cx: &App) -> MenuItem {
        let (mode, key) = (self.mode.clone(), self.window_key.clone());
        let item = Entry::new(
            "configure",
            t(cx, space::REPO_PANEL_CONFIGURE_LABEL, &[]),
            "settings-gear",
        );
        MenuItem::item(item, move |cx| {
            show_repos(&mode, &key, Some(repo.clone()), cx);
        })
    }

    /// Rename, close and remove of an imported repository.
    fn record_items(
        &self,
        items: &mut Vec<MenuItem>,
        id: String,
        name: String,
        rename: Run,
        window: WindowId,
        cx: &mut Context<Self>,
    ) {
        items.push(menu_item(
            Entry::new("rename", t(cx, common::ACTION_RENAME_LABEL, &[]), "edit"),
            Some(ShortcutId::TreeRename),
            rename,
        ));
        if self.is_open(&id, cx) {
            let close = Entry::new("close", t(cx, common::ACTION_CLOSE_LABEL, &[]), "close");
            let (workspace, id) = (self.workspace.downgrade(), id.clone());
            items.push(MenuItem::item(close, move |cx| {
                workspace
                    .update(cx, |w, cx| w.close_repo_workspace(&id, cx))
                    .ok();
            }));
        }
        let view = cx.weak_entity();
        items.push(MenuItem::Item {
            entry: Entry::new("remove", t(cx, common::ACTION_REMOVE_LABEL, &[]), "trash"),
            danger: true,
            shortcut: Some(ShortcutId::TreeDelete),
            run: act(&view, move |this, cx| {
                this.confirm_remove(id.clone(), name.clone(), window, cx);
            }),
        });
    }

    fn open_terminal(&self, repo: String, cwd: String, cx: &App) -> MenuItem {
        let (tabs, workspace) = (self.tabs.downgrade(), self.workspace.downgrade());
        let item = Entry::new(
            "open-terminal",
            t(cx, common::ACTION_OPEN_TERMINAL_LABEL, &[]),
            "terminal-bash",
        );
        MenuItem::item(item, move |cx| {
            workspace
                .update(cx, |w, cx| w.open_repo_workspace(&repo, cx))
                .ok();
            let open = OpenTerminal {
                workspace_id: repo.clone(),
                cwd: cwd.clone(),
                code_repo_id: repo.clone(),
                ..OpenTerminal::default()
            };
            tabs.update(cx, |tabs, cx| tabs.open_terminal(open, cx))
                .ok();
        })
    }
}

pub(super) type Run = Rc<dyn Fn(&mut App)>;

/// A menu action on the panel.
pub(super) fn act(
    view: &WeakEntity<RepoList>,
    f: impl Fn(&mut RepoList, &mut Context<RepoList>) + 'static,
) -> Run {
    let view = view.clone();
    Rc::new(move |cx| {
        view.update(cx, |this, cx| f(this, cx)).ok();
    })
}

fn menu_item(entry: Entry, shortcut: Option<ShortcutId>, run: Run) -> MenuItem {
    MenuItem::Item {
        entry,
        danger: false,
        shortcut,
        run,
    }
}

fn copy_path(path: &str, cx: &App) -> MenuItem {
    let path = path.to_owned();
    let item = Entry::new(
        "copy-path",
        t(cx, common::ACTION_COPY_PATH_LABEL, &[]),
        "copy",
    );
    MenuItem::item(item, move |cx| {
        let said = t(cx, common::COPY_COPIED_PATH_ANNOUNCE, &[]);
        announce::copy(path.clone(), said, cx);
    })
}

fn colour_menu(view: &WeakEntity<RepoList>, id: &str, current: &str, cx: &App) -> MenuItem {
    let rows = hue::CHOICES
        .map(|name| {
            let value = SharedString::from(format!("color-{name}"));
            let id = id.to_owned();
            let row = Entry::plain(value.clone(), t(cx, hue::label(name), &[])).swatch(name);
            RadioRow::Option(Box::new(RadioOption {
                entry: row,
                value: Some(value),
                rerun: false,
                run: act(view, move |this, cx| this.set_color(id.clone(), name, cx)),
            }))
        })
        .to_vec();
    MenuItem::Submenu {
        entry: Entry::new(
            "color",
            t(cx, common::FIELD_COLOUR_LABEL, &[]),
            "symbol-color",
        ),
        items: vec![MenuItem::Radio {
            id: "color-radio".into(),
            value: Some(format!("color-{current}").into()),
            items: rows,
        }],
    }
}
