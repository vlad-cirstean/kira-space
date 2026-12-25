//! The side panel: the run files as rows, and the live runs under them.

use super::strip::smart_badge;
use gpui_component::v_flex;
use kira_ui::controls::muted;
use kira_ui::controls::note;
use kira_ui::layout;
use kira_ui::layout::spacer;
use kira_ui::overlay::DelayedTooltip as _;
use kira_ui::scale::IconSize;
use kira_ui::scale::SCRIPT_ROW_EXTRA;
use kira_ui::scale::SCRIPT_ROW_LINE;
use kira_ui::scale::Space;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, Point, Render, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Task, Window, div, px,
};
use gpui_component::input::InputState;
use kira_core::actions::{Actions, ShowProjectPanel};
use kira_core::behaviour::reorder::move_block;
use kira_core::behaviour::view_state::KeptState;
use kira_core::clock::Clock;
use kira_core::commands::{Commands, Registration};
use kira_core::dialogs::confirm::{Choice, Question, Tone};
use kira_core::dialogs::context_menu::{Entry, MenuItem, run_shortcut};
use kira_core::persisted::Persisted;
use kira_core::scripts::CustomScripts;
use kira_core::shortcuts::{Scope, Shortcut, ShortcutId};
use kira_core::slices::SliceWindow;
use kira_core::stores::Shared;
use kira_core::text::t;
use kira_core::view::collection_menu::{MoveToCollection, move_to_collection};
use kira_core::view::hue::band;
use kira_core::view::overlays::{OverlayRegistry, open_menu};
use kira_core::view::panel_search::{PanelSearch, panel_search};
use kira_core::view::tree_panel::{SearchField, header_button, rename_field, row_height};
use kira_i18n::messages::catalog::{automations as msg, common};
use kira_query::client;
use kira_query::error::error_text;
use kira_ui::controls::{
    ButtonSize, ButtonVariant, InlineKind, SpinnerIcon, action_button, empty_state, inline_state,
    spinner,
};
use kira_ui::forms::InlineEdit;
use kira_ui::icon::icon;
use kira_ui::list::{ListHandle, ListRow, RowCtx, virtual_list};
use kira_ui::mark::{mark, text};
use kira_ui::overlay::{tooltip_card, tooltip_of};
use kira_ui::panel::panel;
use kira_ui::style::{KiraStyle as _, TextSize, Truncate};
use kira_ui::timer::Interval;
use kira_ui::tokens::colours;
use kira_ui::tree::{RowShell, row_shell, row_surface};
use kira_wire::Method;
use kira_wire::bridge as b;
use kira_wire::scriptruns::{NextFiresArgs, Run};
use kira_wire::scripts::{
    CustomScript, CustomScriptFields, DeleteArgs, DeleteCollectionArgs, MoveArgs,
    RenameCollectionArgs, Schedule,
};
use serde::Serialize;
use serde::de::DeserializeOwned;

use super::data::{Automations, observe_scripts};
use super::dialogs::{Dialogs, RunRequest};
use super::flow::{self, TabKey, Win};
use super::live::LiveRuns;
use super::restore::RestoreBanner;
use super::{
    PanelRow, command_summary, config_name, free_collection_name, live_by_script, panel_is_empty,
    panel_rows, schedule_text,
};

const COLLAPSED_KEY: &str = "kira.automations.collapsedCollections";
const SEARCH_KEY: &str = "automations:panel:search";

/// What a row is, kept for the list's callbacks.
#[derive(Clone)]
enum Item {
    Script { id: String, collection: String },
    Broken { file: String },
    Group { name: String, open: bool },
}

/// What a script row shows, owned so the list can draw it.
#[derive(Clone)]
struct ScriptRow {
    script: CustomScript,
    problem: bool,
    live_run: Option<Run>,
    live_tab: bool,
    scheduled: Option<String>,
}

enum Draw {
    Script(Box<ScriptRow>),
    Broken(String),
    Group {
        name: String,
        count: usize,
        open: bool,
    },
}

const ASK_AGAIN_MS: i64 = 60_000;

/// Where a script dragged into another collection shows until it is dropped.
#[derive(Clone, PartialEq)]
struct Preview {
    id: String,
    into: String,
    before: Option<String>,
}

struct NextFire {
    /// Cron and zone.
    key: (String, String),
    at: Option<i64>,
    asked: i64,
}

pub(crate) struct SidePanel {
    win: Win,
    store: Entity<Automations>,
    running: Entity<LiveRuns>,
    restore: Entity<RestoreBanner>,
    chords: Vec<Registration>,
    search: SearchField<Self>,
    query: String,
    collapsed: Vec<String>,
    list: ListHandle,
    keys: Vec<SharedString>,
    items: Vec<Item>,
    preview: Option<Preview>,
    selected: Option<String>,
    renaming: Option<(String, Entity<InlineEdit>)>,
    error: Option<String>,
    next_fires: Vec<NextFire>,
    tick: Option<Interval>,
    _subscriptions: Vec<Subscription>,
}

impl SidePanel {
    pub(crate) fn new(win: &SliceWindow, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let store = Automations::of(cx);
        let mode = win.stores.mode.clone();
        let running = cx.new(|cx| LiveRuns::new(Win::of(win), cx));
        let restore = cx.new(|cx| RestoreBanner::new(&Win::of(win), cx));
        let (mut search, typed) = SearchField::new(
            window,
            cx,
            |this: &mut Self| &mut this.search,
            |this, query, cx| this.set_query(query, cx),
        );
        let kept = cx
            .try_global::<KeptState>()
            .and_then(|kept| kept.read::<String>(SEARCH_KEY))
            .unwrap_or_default();
        if !kept.is_empty() {
            search.shown = true;
            search
                .input
                .update(cx, |input, cx| input.set_value(&kept, window, cx));
        }
        let mut subscriptions = vec![
            typed,
            cx.observe(&store, |_, _, cx| cx.notify()),
            cx.observe(&win.stores.tabs, |_, _, cx| cx.notify()),
        ];
        subscriptions.extend(observe_scripts(cx));
        subscriptions.push(cx.observe_in(&mode, window, |this, _, window, cx| {
            this.hold_chords(window, cx);
        }));
        let mut panel = Self {
            win: Win::of(win),
            store,
            running,
            restore,
            chords: Vec::new(),
            search,
            query: kept,
            collapsed: Persisted::read(COLLAPSED_KEY, cx).unwrap_or_default(),
            list: ListHandle::keeping_scroll(),
            keys: Vec::new(),
            items: Vec::new(),
            preview: None,
            selected: None,
            renaming: None,
            error: None,
            next_fires: Vec::new(),
            tick: None,
            _subscriptions: subscriptions,
        };
        panel.hold_chords(window, cx);
        panel
    }

    /// The new-script chords, while this module is the one shown.
    fn hold_chords(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.win.mode.read(cx).active() != "automations" {
            self.chords.clear();
            return;
        }
        if !self.chords.is_empty() {
            return;
        }
        for (id, smart) in [
            (ShortcutId::AppNew, false),
            (ShortcutId::AppNewAlternate, true),
        ] {
            let weak = cx.weak_entity();
            self.chords.push(Commands::register(
                window,
                id,
                move |window, cx| {
                    Actions::run(ShowProjectPanel, window.window_handle(), cx);
                    weak.update(cx, |this, cx| this.create(smart, "", cx)).ok();
                },
                cx,
            ));
        }
    }

    fn set_query(&mut self, query: &str, cx: &mut Context<Self>) {
        query.clone_into(&mut self.query);
        if cx.has_global::<KeptState>() {
            cx.global_mut::<KeptState>().write(SEARCH_KEY, &self.query);
        }
        cx.notify();
    }

    fn set_collapsed(&mut self, collapsed: Vec<String>, cx: &mut Context<Self>) {
        self.collapsed = collapsed;
        Persisted::write(COLLAPSED_KEY, &self.collapsed, cx).ok();
        cx.notify();
    }

    fn set_group(&mut self, name: &str, open: bool, cx: &mut Context<Self>) {
        let mut next: Vec<String> = self
            .collapsed
            .iter()
            .filter(|n| *n != name)
            .cloned()
            .collect();
        if !open {
            next.push(name.to_owned());
        }
        self.set_collapsed(next, cx);
    }

    fn item(&self, key: &str) -> Option<&Item> {
        let at = self.keys.iter().position(|k| k.as_ref() == key)?;
        self.items.get(at)
    }

    fn fail(&mut self, error: Option<String>, cx: &mut Context<Self>) {
        self.error = error;
        cx.notify();
    }

    /// Sends a write and keeps its refusal; `then` runs on success.
    fn write<A: Serialize, R: DeserializeOwned + 'static>(
        &mut self,
        method: Method<A, R>,
        args: A,
        then: impl FnOnce(&mut Self, R, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        self.fail(None, cx);
        let call = client::call(method, args, cx);
        cx.spawn(async move |this, cx| {
            let result = call.wait().await;
            this.update(cx, |this, cx| match result {
                Ok(value) => then(this, value, cx),
                Err(error) => this.fail(Some(error_text(&error)), cx),
            })
            .ok();
        })
        .detach();
    }

    /// Keeps the refusal of a started run.
    fn watch(&mut self, task: Task<Result<(), String>>, cx: &mut Context<Self>) {
        self.fail(None, cx);
        cx.spawn(async move |this, cx| {
            if let Err(error) = task.await {
                this.update(cx, |this, cx| this.fail(Some(error), cx)).ok();
            }
        })
        .detach();
    }

    fn run(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(script) = self.store.read(cx).script(id, cx).cloned() else {
            return;
        };
        let task = flow::run_script(&self.win, &script, RunRequest::script(id), cx);
        self.watch(task, cx);
    }

    fn run_now(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(script) = self.store.read(cx).script(id, cx) else {
            return;
        };
        let Some(schedule) = &script.schedule else {
            return;
        };
        let key = TabKey {
            script_id: id.to_owned(),
            task_id: schedule.task_id.clone(),
            branch_id: schedule.branch_id.clone(),
        };
        if !flow::focus_live(&self.win, &key, cx) {
            Dialogs::of(&self.win.key, cx).update(cx, |d, cx| d.open_run_now(id.to_owned(), cx));
        }
    }

    fn edit_file(&mut self, file: String, cx: &mut Context<Self>) {
        Dialogs::of(&self.win.key, cx).update(cx, |d, cx| d.open_file(file, cx));
    }

    /// A new run starts from a small valid example, opened as text.
    pub(crate) fn create(&mut self, smart: bool, collection: &str, cx: &mut Context<Self>) {
        let (name, command) = if smart {
            (
                msg::SCRIPT_NEW_SMART_LABEL,
                msg::SCRIPT_PROMPT_EXAMPLE_EXAMPLE,
            )
        } else {
            (msg::SCRIPT_NEW_LABEL, msg::SCRIPT_COMMAND_EXAMPLE_EXAMPLE)
        };
        let fields = CustomScriptFields {
            name: t(cx, name, &[]),
            command: t(cx, command, &[]),
            kind: if smart { "smart" } else { "script" }.into(),
            smart: smart.then(|| self.store.read(cx).default_smart()),
            dir_mode: "kira".into(),
            color: "none".into(),
            collection: collection.to_owned(),
            ..CustomScriptFields::default()
        };
        // The web sends null, not an empty map, when no secret was typed.
        let args = serde_json::json!({ "fields": fields, "secretValues": null });
        let create: Method<(serde_json::Value,), CustomScript> =
            Method::new(b::CUSTOM_SCRIPTS_SERVICE_CREATE.name());
        self.write(
            create,
            (args,),
            |this, created, cx| {
                if !created.collection.is_empty() {
                    this.set_group(&created.collection, true, cx);
                }
                this.edit_file(format!("{}.yaml", created.id), cx);
            },
            cx,
        );
    }

    fn move_script(
        &mut self,
        id: &str,
        collection: &str,
        before_id: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let args = MoveArgs {
            id: id.to_owned(),
            collection: collection.to_owned(),
            before_id,
        };
        self.write(b::CUSTOM_SCRIPTS_SERVICE_MOVE, (args,), |_, (), _| {}, cx);
    }

    fn move_to_new(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(scripts) = Shared::<CustomScripts>::try_get(cx) else {
            return;
        };
        let base = t(cx, common::NEW_COLLECTION_LABEL, &[]);
        let name = free_collection_name(&base, scripts.read(cx).collections());
        self.start_rename(&name, window, cx);
        let args = MoveArgs {
            id: id.to_owned(),
            collection: name,
            before_id: None,
        };
        self.write(
            b::CUSTOM_SCRIPTS_SERVICE_MOVE,
            (args,),
            move |this, (), cx| {
                if let Some((name, _)) = &this.renaming {
                    let name = name.clone();
                    this.set_group(&name, true, cx);
                }
            },
            cx,
        );
    }

    fn start_rename(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let label = t(cx, common::COLLECTION_LABEL, &[]);
        let old = name.to_owned();
        let editor = rename_field(
            "script-collection-rename-input",
            label,
            name,
            move |this: &mut Self, next, cx| this.rename(&old, next.to_owned(), cx),
            |this: &mut Self, cx| {
                this.renaming = None;
                cx.notify();
            },
            window,
            cx,
        );
        self.renaming = Some((name.to_owned(), editor));
        cx.notify();
    }

    fn rename(&mut self, name: &str, next: String, cx: &mut Context<Self>) {
        self.renaming = None;
        let was_closed = self.collapsed.iter().any(|n| n == name);
        let args = RenameCollectionArgs {
            name: name.to_owned(),
            new_name: next.clone(),
        };
        let name = name.to_owned();
        self.write(
            b::CUSTOM_SCRIPTS_SERVICE_RENAME_COLLECTION,
            (args,),
            move |this, (), cx| {
                if was_closed {
                    this.set_group(&name, true, cx);
                    this.set_group(&next, false, cx);
                }
            },
            cx,
        );
    }

    /// Asks in the window's confirm dialog; `yes` runs on confirm.
    fn ask(
        &mut self,
        question: Question,
        yes: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some(overlays) = OverlayRegistry::of(window.window_handle().window_id(), cx) else {
            return;
        };
        let panel = cx.weak_entity();
        overlays.confirm.update(cx, |dialog, cx| {
            dialog.ask(
                question,
                move |choice, cx| {
                    if choice == Choice::Confirm {
                        panel.update(cx, yes).ok();
                    }
                },
                cx,
            );
        });
    }

    fn remove(&mut self, id: &str, window: &Window, cx: &mut Context<Self>) {
        let Some(script) = self.store.read(cx).script(id, cx) else {
            return;
        };
        let module = t(cx, common::MODULE_AUTOMATIONS_LABEL, &[]);
        let question = Question {
            title: t(cx, msg::SCRIPT_REMOVE_CONFIRM_TITLE, &[]),
            message: t(
                cx,
                msg::SCRIPT_REMOVE_CONFIRM_BODY,
                &[
                    ("name", script.name.clone().into()),
                    ("module", module.into()),
                ],
            ),
            confirm_label: t(cx, common::ACTION_REMOVE_LABEL, &[]),
            tone: Tone::Danger,
            secondary_label: String::new(),
            run: None,
        };
        let id = id.to_owned();
        self.ask(
            question,
            move |this, cx| {
                this.write(
                    b::CUSTOM_SCRIPTS_SERVICE_DELETE,
                    (DeleteArgs { id },),
                    |_, (), _| {},
                    cx,
                );
            },
            window,
            cx,
        );
    }

    fn remove_collection(&mut self, name: &str, window: &Window, cx: &mut Context<Self>) {
        let question = Question::delete(
            t(cx, common::DELETE_COLLECTION_CONFIRM_TITLE, &[]),
            t(
                cx,
                msg::COLLECTION_DELETE_CONFIRM_BODY,
                &[("name", name.to_owned().into())],
            ),
            cx,
        );
        let name = name.to_owned();
        self.ask(
            question,
            move |this, cx| {
                this.write(
                    b::CUSTOM_SCRIPTS_SERVICE_DELETE_COLLECTION,
                    (DeleteCollectionArgs { name },),
                    |_, (), _| {},
                    cx,
                );
            },
            window,
            cx,
        );
    }

    /// A menu item that acts on this panel.
    fn menu_item(
        &self,
        entry: Entry,
        shortcut: Option<ShortcutId>,
        danger: bool,
        window: &Window,
        cx: &Context<Self>,
        run: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> MenuItem {
        let (panel, handle) = (cx.weak_entity(), window.window_handle());
        let run = Rc::new(run);
        MenuItem::action(entry, shortcut, danger, move |cx| {
            let (panel, run) = (panel.clone(), run.clone());
            // The menu runs inside the window's own update, where the handle is taken.
            cx.defer(move |cx| {
                handle
                    .update(cx, |_, window, cx| {
                        panel.update(cx, |this, cx| run(this, window, cx)).ok();
                    })
                    .ok();
            });
        })
    }

    fn new_items(&self, collection: &str, window: &Window, cx: &Context<Self>) -> Vec<MenuItem> {
        let root = collection.is_empty();
        [
            (
                false,
                "new-script",
                msg::SCRIPT_NEW_LABEL,
                "add",
                ShortcutId::AppNew,
            ),
            (
                true,
                "new-smart-script",
                msg::SCRIPT_NEW_SMART_LABEL,
                "sparkle",
                ShortcutId::AppNewAlternate,
            ),
        ]
        .into_iter()
        .map(|(smart, id, label, glyph, chord)| {
            let collection = collection.to_owned();
            self.menu_item(
                Entry::new(id, t(cx, label, &[]), glyph),
                root.then_some(chord),
                false,
                window,
                cx,
                move |this, _, cx| this.create(smart, &collection, cx),
            )
        })
        .collect()
    }

    fn move_menu(&self, script: &CustomScript, cx: &Context<Self>) -> MenuItem {
        let panel = cx.weak_entity();
        let collections: Vec<String> = Shared::<CustomScripts>::try_get(cx)
            .map(|s| {
                s.read(cx)
                    .collections()
                    .iter()
                    .map(|c| c.name.clone())
                    .collect()
            })
            .unwrap_or_default();
        let current = (!script.collection.is_empty()).then(|| script.collection.clone());
        let (here, script_id) = (current.clone(), script.id.clone());
        let spec = MoveToCollection {
            collections: collections.into_iter().map(|c| (c.clone(), c)).collect(),
            current,
            allow_none: true,
            can_move: Rc::new(move |to| to != here.as_deref()),
            on_move: Rc::new(move |to: Option<String>, cx: &mut App| {
                let (script_id, target) = (script_id.clone(), to.unwrap_or_default());
                panel
                    .update(cx, |this, cx| {
                        this.move_script(&script_id, &target, None, cx);
                    })
                    .ok();
            }),
            on_new: None,
        };
        move_to_collection(spec, cx)
    }

    fn script_menu(&self, id: &str, window: &Window, cx: &Context<Self>) -> Vec<MenuItem> {
        let Some(script) = self.store.read(cx).script(id, cx) else {
            return Vec::new();
        };
        let item =
            |entry_id: &'static str, label, glyph, run: fn(&mut Self, &str, &mut Context<Self>)| {
                let id = script.id.clone();
                self.menu_item(
                    Entry::new(entry_id, t(cx, label, &[]), glyph),
                    None,
                    false,
                    window,
                    cx,
                    move |this, _, cx| run(this, &id, cx),
                )
            };
        let mut items = vec![item(
            "run",
            common::ACTION_RUN_LABEL,
            "play",
            |this, id, cx| {
                this.run(id, cx);
            },
        )];
        if script.schedule.is_some() {
            items.push(item(
                "run-now",
                msg::SCRIPT_RUN_NOW_LABEL,
                "debug-start",
                |this, id, cx| this.run_now(id, cx),
            ));
            items.push(item(
                "edit-target",
                msg::SCRIPT_EDIT_TARGET_LABEL,
                "target",
                |this, id, cx| {
                    let id = id.to_owned();
                    Dialogs::of(&this.win.key, cx).update(cx, |d, cx| d.open_target(id, cx));
                },
            ));
        }
        items.push(item(
            "edit-file",
            msg::SCRIPT_EDIT_FILE_LABEL,
            "edit",
            |this, id, cx| this.edit_file(format!("{id}.yaml"), cx),
        ));
        items.push(MenuItem::Separator);
        let mut move_to = self.move_menu(script, cx);
        if let MenuItem::Submenu { items, .. } = &mut move_to {
            let id = script.id.clone();
            items.push(self.menu_item(
                Entry::new(
                    "move-to-new",
                    t(cx, common::NEW_COLLECTION_LABEL, &[]),
                    "new-folder",
                ),
                None,
                false,
                window,
                cx,
                move |this, window, cx| this.move_to_new(&id, window, cx),
            ));
        }
        items.push(move_to);
        items.push(MenuItem::Separator);
        let id = script.id.clone();
        items.push(self.menu_item(
            Entry::new("remove", t(cx, common::ACTION_REMOVE_LABEL, &[]), "trash"),
            Some(ShortcutId::TreeDelete),
            true,
            window,
            cx,
            move |this, window, cx| this.remove(&id, window, cx),
        ));
        items
    }

    fn group_menu(&self, name: &str, window: &Window, cx: &Context<Self>) -> Vec<MenuItem> {
        let mut items = self.new_items(name, window, cx);
        // The new-script chords create outside any collection, so a group's items show none.
        let (renamed, removed) = (name.to_owned(), name.to_owned());
        items.push(self.menu_item(
            Entry::new("rename", t(cx, common::ACTION_RENAME_LABEL, &[]), "edit"),
            Some(ShortcutId::TreeRename),
            false,
            window,
            cx,
            move |this, window, cx| this.start_rename(&renamed, window, cx),
        ));
        items.push(MenuItem::Separator);
        items.push(self.menu_item(
            Entry::new("delete", t(cx, common::ACTION_DELETE_LABEL, &[]), "trash"),
            Some(ShortcutId::TreeDelete),
            true,
            window,
            cx,
            move |this, window, cx| this.remove_collection(&removed, window, cx),
        ));
        items
    }

    /// Asks the backend for each shown schedule's next fire, by cron and zone: again once that
    /// time passed, and after a while when the ask gave none.
    fn want_next_fire(&mut self, schedule: &Schedule, cx: &mut Context<Self>) -> Option<i64> {
        let key = (schedule.cron.clone(), schedule.timezone.clone());
        let now = Clock::now(cx).as_millisecond();
        if let Some(held) = self.next_fires.iter().find(|f| f.key == key) {
            let stale = match held.at {
                Some(at) => at <= now,
                None => now - held.asked >= ASK_AGAIN_MS,
            };
            if !stale {
                return held.at;
            }
        }
        self.next_fires.retain(|f| f.key != key);
        self.next_fires.push(NextFire {
            key: key.clone(),
            at: None,
            asked: now,
        });
        let call = client::call(
            b::SCRIPT_RUNS_SERVICE_NEXT_FIRES,
            (NextFiresArgs {
                cron: key.0.clone(),
                timezone: key.1.clone(),
                count: 1,
            },),
            cx,
        );
        cx.spawn(async move |this, cx| {
            let Ok(times) = call.wait().await else { return };
            this.update(cx, |this, cx| {
                if let Some(held) = this.next_fires.iter_mut().find(|f| f.key == key) {
                    held.at = times.first().copied();
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        None
    }

    fn rows(&mut self, cx: &mut Context<Self>) -> (Vec<ListRow>, Vec<Draw>, bool) {
        let store = self.store.clone();
        let schedules: Vec<Schedule> = store
            .read(cx)
            .scripts(cx)
            .iter()
            .filter_map(|s| s.schedule.clone())
            .filter(|s| s.enabled)
            .collect();
        for schedule in &schedules {
            self.want_next_fire(schedule, cx);
        }
        let live_tabs = flow::live_scripts(&self.win, cx);
        let scripts = Shared::<CustomScripts>::try_get(cx);
        let collections = scripts
            .as_ref()
            .map(|s| s.read(cx).collections().to_vec())
            .unwrap_or_default();
        let state = store.read(cx);
        let all = state.scripts(cx);
        let empty = panel_is_empty(all, state.problems(cx));
        let live = live_by_script(state.runs());
        let mut visible = panel_rows(
            all,
            &collections,
            state.problems(cx),
            &self.query,
            &self.collapsed,
        );
        if let Some(preview) = &self.preview {
            show_preview(&mut visible, preview);
        }

        self.keys.clear();
        self.items.clear();
        let (mut list, mut draws) = (Vec::new(), Vec::new());
        for row in &visible {
            let key: SharedString = row.key().into();
            let testid = match row {
                PanelRow::Script { .. } => "script-item",
                PanelRow::Broken(_) => "script-broken-item",
                PanelRow::Group { .. } => "script-group-item",
            };
            let mut out = ListRow::new(key.clone(), testid);
            out.depth = row.depth();
            let (item, draw) = match row {
                PanelRow::Script {
                    script, problem, ..
                } => {
                    out.label = Some(script.name.clone().into());
                    let scheduled = script.schedule.as_ref().map(|s| {
                        let at = self
                            .next_fires
                            .iter()
                            .find(|f| f.key.0 == s.cron && f.key.1 == s.timezone)
                            .and_then(|f| f.at);
                        schedule_text(s, at, cx)
                    });
                    (
                        Item::Script {
                            id: script.id.clone(),
                            collection: script.collection.clone(),
                        },
                        Draw::Script(Box::new(ScriptRow {
                            script: (*script).clone(),
                            problem: problem.is_some(),
                            live_run: live.get(script.id.as_str()).map(|r| (*r).clone()),
                            live_tab: live_tabs.contains(&script.id),
                            scheduled,
                        })),
                    )
                }
                PanelRow::Broken(problem) => {
                    out.label = Some(config_name(&problem.file).to_owned().into());
                    (
                        Item::Broken {
                            file: problem.file.clone(),
                        },
                        Draw::Broken(problem.file.clone()),
                    )
                }
                PanelRow::Group { name, count, open } => {
                    out.label = Some((*name).to_owned().into());
                    out.has_children = *count > 0;
                    out.expanded = *open;
                    (
                        Item::Group {
                            name: (*name).to_owned(),
                            open: *open,
                        },
                        Draw::Group {
                            name: (*name).to_owned(),
                            count: *count,
                            open: *open,
                        },
                    )
                }
            };
            self.keys.push(key);
            self.items.push(item);
            list.push(out);
            draws.push(draw);
        }
        (list, draws, empty)
    }

    fn key_of(&self, index: usize) -> Option<SharedString> {
        self.keys.get(index).cloned()
    }

    fn toggle_section_group(&mut self, key: &str, cx: &mut Context<Self>) {
        if let Some(Item::Group { name, open }) = self.item(key).cloned() {
            self.set_group(&name, !open, cx);
        }
    }

    fn set_open(&mut self, key: &str, open: bool, cx: &mut Context<Self>) {
        if let Some(Item::Group { name, .. }) = self.item(key).cloned() {
            self.set_group(&name, open, cx);
        }
    }

    /// Double click and Enter: a run file opens, a group folds. Nothing starts.
    fn open(&mut self, key: &str, cx: &mut Context<Self>) {
        match self.item(key).cloned() {
            Some(Item::Script { id, .. }) => self.edit_file(format!("{id}.yaml"), cx),
            Some(Item::Broken { file }) => self.edit_file(file, cx),
            Some(Item::Group { .. }) => self.toggle_section_group(key, cx),
            None => {}
        }
    }

    fn row_menu(
        &mut self,
        key: &str,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.selected = Some(key.to_owned());
        let items = match self.item(key) {
            Some(Item::Script { id, .. }) => self.script_menu(id, window, cx),
            Some(Item::Group { name, .. }) => self.group_menu(name, window, cx),
            _ => return,
        };
        open_menu(window, at, items, cx);
        cx.notify();
    }

    /// The tree's chords, while no text input holds the focus.
    fn chord(&mut self, chord: &Shortcut, window: &mut Window, cx: &mut Context<Self>) {
        let Some(key) = self.list.active().or_else(|| {
            self.selected
                .as_ref()
                .map(|s| SharedString::from(s.clone()))
        }) else {
            cx.propagate();
            return;
        };
        if chord.id == ShortcutId::TreeCopyName {
            let name = match self.item(&key) {
                Some(Item::Script { id, .. }) => {
                    self.store.read(cx).script(id, cx).map(|s| s.name.clone())
                }
                Some(Item::Group { name, .. }) => Some(name.clone()),
                Some(Item::Broken { file }) => Some(file.clone()),
                None => None,
            };
            if let Some(name) = name {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(name));
            }
            return;
        }
        let items = match self.item(&key) {
            Some(Item::Script { id, .. }) => self.script_menu(id, window, cx),
            Some(Item::Group { name, .. }) => self.group_menu(name, window, cx),
            _ => Vec::new(),
        };
        if !run_shortcut(&items, chord.id, cx) {
            cx.propagate();
        }
    }

    /// A drag: scripts move within and between collections, collections among
    /// themselves. A search shows a subset, so it pauses both.
    fn reorder(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        let (Some(dragged), Some(target)) = (self.items.get(from), self.items.get(to)) else {
            return;
        };
        let Some(scripts) = Shared::<CustomScripts>::try_get(cx) else {
            return;
        };
        if !self.query.trim().is_empty() {
            return;
        }
        match (dragged.clone(), target.clone()) {
            (
                Item::Script { id, collection },
                Item::Script {
                    id: target,
                    collection: into,
                },
            ) => {
                if collection != into {
                    self.move_script(&id, &into, Some(target), cx);
                    return;
                }
                let ids: Vec<String> = scripts
                    .read(cx)
                    .scripts()
                    .iter()
                    .filter(|s| s.collection == collection)
                    .map(|s| s.id.clone())
                    .collect();
                let next = move_block(&ids, &[id], &target);
                scripts.update(cx, |s, cx| s.reorder_scripts(&collection, next, cx));
            }
            (Item::Script { id, collection }, Item::Group { name, .. }) if collection != name => {
                self.move_script(&id, &name, None, cx);
            }
            (Item::Group { name, .. }, Item::Group { name: target, .. }) => {
                let names: Vec<String> = scripts
                    .read(cx)
                    .collections()
                    .iter()
                    .map(|c| c.name.clone())
                    .collect();
                let next = move_block(&names, &[name], &target);
                scripts.update(cx, |s, cx| s.reorder_collections(next, cx));
            }
            _ => {}
        }
    }

    /// A script held over another collection previews there; over its own it goes back.
    fn drag_over(&mut self, from: &str, over: &str, cx: &mut Context<Self>) {
        if !self.query.trim().is_empty() {
            return;
        }
        let Some(Item::Script { id, collection }) = self.item(from).cloned() else {
            return;
        };
        let spot = match self.item(over) {
            Some(Item::Script {
                id: target,
                collection: into,
            }) if *into != collection => Some((into.clone(), Some(target.clone()))),
            Some(Item::Group { name, .. }) if *name != collection => Some((name.clone(), None)),
            _ => None,
        };
        let next = spot.map(|(into, before)| Preview { id, into, before });
        if next != self.preview {
            self.preview = next;
            cx.notify();
        }
    }

    fn drop_preview(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(preview) = self.preview.take() else {
            return false;
        };
        self.move_script(&preview.id, &preview.into, preview.before, cx);
        cx.notify();
        true
    }

    fn tree(&mut self, rows: Vec<ListRow>, draws: Vec<Draw>, cx: &mut Context<Self>) -> AnyElement {
        let tall = draws
            .iter()
            .any(|d| matches!(d, Draw::Script(row) if row.scheduled.is_some()));
        let height =
            row_height(cx) + px(SCRIPT_ROW_EXTRA + if tall { SCRIPT_ROW_LINE } else { 0.0 });
        let draws = Rc::new(draws);
        let selected = self.selected.clone();
        let renaming = self.renaming.clone();
        let panel = cx.weak_entity();
        let keys = self.keys.clone();
        let now = Clock::now(cx).as_millisecond();
        let stops = self.list.clone();
        let render = {
            let panel = panel.clone();
            move |at: RowCtx, _: &mut Window, cx: &mut App| {
                let key = keys[at.index].clone();
                let chosen = selected.as_deref() == Some(key.as_ref());
                // Each row holds the focus itself, so a focused row takes Enter.
                let focus = stops.row_focus(&key, at.active, cx);
                match &draws[at.index] {
                    Draw::Script(row) => script_row(&key, &focus, row, chosen, now, &panel, cx),
                    Draw::Broken(file) => broken_row(&key, &focus, file, chosen, cx),
                    Draw::Group { name, count, open } => {
                        let editor = renaming
                            .as_ref()
                            .filter(|(n, _)| n == name)
                            .map(|(_, e)| e.clone());
                        group_row(
                            (&key, &focus),
                            name,
                            (*count, *open),
                            chosen,
                            editor,
                            &panel,
                            cx,
                        )
                    }
                }
            }
        };
        let at_row = |f: fn(&mut Self, &str, &mut Context<Self>)| {
            let panel = panel.clone();
            move |index: usize, _: &mut Window, cx: &mut App| {
                panel
                    .update(cx, |this, cx| {
                        if let Some(key) = this.key_of(index) {
                            f(this, &key, cx);
                        }
                    })
                    .ok();
            }
        };
        let select = at_row(|this, key, cx| {
            this.selected = Some(key.to_owned());
            cx.notify();
        });
        let open = at_row(|this, key, cx| this.open(key, cx));
        let (toggle, menu, reorder) = (panel.clone(), panel.clone(), panel.clone());
        let (over, dropped) = (panel.clone(), panel.clone());
        let groups = group_ranges(&rows);
        let list = virtual_list("virtual-list", Rc::new(rows), height, render)
            .grouped("script-group-entry", groups)
            .part("script-list")
            .drag_preview(
                move |from, to, _, cx| {
                    over.update(cx, |this, cx| this.drag_over(from, to, cx))
                        .ok();
                },
                move |_, _, cx| {
                    dropped
                        .update(cx, |this, cx| this.drop_preview(cx))
                        .unwrap_or(false)
                },
            )
            .tree(true)
            .handle(&self.list)
            .on_select(select)
            .on_open(open)
            .on_toggle(move |index, expand, _, cx| {
                toggle
                    .update(cx, |this, cx| {
                        if let Some(key) = this.key_of(index) {
                            this.set_open(&key, expand, cx);
                        }
                    })
                    .ok();
            })
            .on_menu(move |index, at, window, cx| {
                menu.update(cx, |this, cx| {
                    if let Some(key) = this.key_of(index) {
                        this.row_menu(&key, at, window, cx);
                    }
                })
                .ok();
            })
            .drag_only(true)
            .on_reorder(move |from, to, _, cx| {
                reorder
                    .update(cx, |this, cx| this.reorder(from, to, cx))
                    .ok();
            });
        div()
            .key_context(Scope::Tree.key_context().unwrap_or_default())
            .size_full()
            .on_action(cx.listener(Self::chord))
            .child(list)
            .into_any_element()
    }
}

/// Moves the dragged script's row to where the preview puts it. A closed collection shows no
/// rows, so nothing moves.
fn show_preview(rows: &mut Vec<PanelRow<'_>>, preview: &Preview) {
    let is = |row: &PanelRow<'_>, id: &str| matches!(row, PanelRow::Script { script, .. } if script.id == id);
    let header = rows
        .iter()
        .position(|row| matches!(row, PanelRow::Group { name, .. } if *name == preview.into));
    if !preview.into.is_empty()
        && !header.is_some_and(|at| matches!(rows[at], PanelRow::Group { open: true, .. }))
    {
        return;
    }
    let Some(from) = rows.iter().position(|row| is(row, &preview.id)) else {
        return;
    };
    let mut row = rows.remove(from);
    if let PanelRow::Script { depth, .. } = &mut row {
        *depth = usize::from(!preview.into.is_empty());
    }
    let before = preview.before.as_deref();
    let at = before
        .and_then(|id| rows.iter().position(|row| is(row, id)))
        .unwrap_or_else(|| {
            let first = header
                .and_then(|_| {
                    rows.iter().position(
                        |row| matches!(row, PanelRow::Group { name, .. } if *name == preview.into),
                    )
                })
                .map_or(0, |at| at + 1);
            let depth = usize::from(!preview.into.is_empty());
            first
                + rows[first..]
                    .iter()
                    .take_while(
                        |row| matches!(row, PanelRow::Script { depth: d, .. } if *d == depth),
                    )
                    .count()
        });
    rows.insert(at, row);
}

/// Each collection's header and runs, as one range of rows.
fn group_ranges(rows: &[ListRow]) -> Vec<std::ops::Range<usize>> {
    let mut out = Vec::new();
    for (at, row) in rows.iter().enumerate() {
        if row.key.starts_with("group:") {
            let runs = rows[at + 1..].iter().take_while(|r| r.depth > 0).count();
            out.push(at..at + 1 + runs);
        }
    }
    out
}

/// The whole row, under the test id and band of what it shows.
fn row_shelled(
    testid: String,
    shell: RowShell,
    focus: &FocusHandle,
    toggle: Option<(gpui::WeakEntity<SidePanel>, String)>,
    cx: &App,
) -> (String, gpui::Stateful<gpui::Div>) {
    let label = if shell.expanded {
        t(cx, common::ACTION_COLLAPSE_LABEL, &[])
    } else {
        t(cx, common::ACTION_EXPAND_LABEL, &[])
    };
    // A script row has no chevron column; only a group folds.
    let row = if shell.has_children {
        row_shell(&shell, label, move |_, cx| {
            if let Some((panel, key)) = &toggle {
                panel
                    .update(cx, |this, cx| this.toggle_section_group(key, cx))
                    .ok();
            }
        })
    } else {
        row_surface(&shell)
    };
    (testid, row.track_focus(focus))
}

fn row_line(words: impl Into<SharedString>) -> gpui::Div {
    muted(words)
        .text_scale(TextSize::Sm)
        .truncated(Truncate::End)
}

fn script_row(
    key: &SharedString,
    focus: &FocusHandle,
    row: &ScriptRow,
    selected: bool,
    now: i64,
    panel: &gpui::WeakEntity<SidePanel>,
    cx: &App,
) -> AnyElement {
    let script = &row.script;
    let hue = band(&script.color);
    let (testid, mut el) = row_shelled(
        format!("script-{}", script.id),
        RowShell {
            key: key.clone(),
            label: script.name.clone().into(),
            depth: usize::from(!script.collection.is_empty()),
            has_children: false,
            expanded: false,
            loading: false,
            selected,
            band: hue,
        },
        focus,
        None,
        cx,
    );
    let mut title = layout::row(Space::S1);
    if script.kind == "smart" {
        title = title.child(smart_badge());
    }
    title = title.child(mark(
        "script-row-name",
        div()
            .truncated(Truncate::End)
            .child(text(script.name.clone())),
    ));
    if script.mcp.as_ref().is_some_and(|m| m.enabled) {
        title = title.child(mark("script-mcp-badge", icon("plug").sized(IconSize::Xs)));
    }
    if row.problem {
        title = title.child(mark(
            "script-row-problem",
            div()
                .text_color(colours::ERROR.hsla())
                .child(icon("error").sized(IconSize::Xs)),
        ));
    }
    let mut lines = v_flex()
        .flex_1()
        .min_w_0()
        .child(title)
        .child(row_line(command_summary(&script.command)));
    if let Some(scheduled) = &row.scheduled {
        lines = lines.child(mark(
            "script-schedule-line",
            div()
                .text_scale(TextSize::Sm)
                .text_color(colours::FG_MUTED.hsla())
                .truncated(Truncate::End)
                .child(
                    layout::row(Space::S1)
                        .child(icon("watch").sized(IconSize::Xs))
                        .child(mark("script-next", div().child(text(scheduled.clone())))),
                ),
        ));
    }
    el = el.child(lines);
    let mut slot = layout::row(Space::S1).flex_none();
    if let Some(run) = &row.live_run {
        el = el.child(mark(
            "run-elapsed",
            row_line(kira_core::runs::elapsed_text(run, now)).flex_none(),
        ));
        slot = slot.child(mark(
            "script-running",
            div().child(spinner(13.0, SpinnerIcon::Loading, None)),
        ));
    }
    let play_label = if row.live_tab {
        msg::SCRIPT_SHOW_RUN_TOOLTIP
    } else {
        common::ACTION_RUN_LABEL
    };
    let (panel, id) = (panel.clone(), script.id.clone());
    slot = slot.child(
        action_button("script-play")
            .icon("play")
            .label(t(cx, play_label, &[]))
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::KiraIcon)
            .on_press(move |_, cx| {
                panel.update(cx, |this, cx| this.run(&id, cx)).ok();
            }),
    );
    el = el.child(mark("script-run-slot", slot));
    let command = script.command.clone();
    el = el.delayed_tooltip(tooltip_of(tooltip_card(command)));
    mark(testid, el)
        .focus(focus)
        .data("nav-key", key.clone())
        .data(
            "hue",
            kira_core::view::hue::resolved(&script.color).to_owned(),
        )
        .into_any_element()
}

fn broken_row(
    key: &SharedString,
    focus: &FocusHandle,
    file: &str,
    selected: bool,
    cx: &App,
) -> AnyElement {
    let name = config_name(file).to_owned();
    let (testid, el) = row_shelled(
        format!("script-broken-{file}"),
        RowShell {
            key: key.clone(),
            label: name.clone().into(),
            depth: 0,
            has_children: false,
            expanded: false,
            loading: false,
            selected,
            band: None,
        },
        focus,
        None,
        cx,
    );
    let el = el
        .child(
            div()
                .text_color(colours::ERROR.hsla())
                .child(icon("error").sized(IconSize::Sm)),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(div().truncated(Truncate::End).child(text(name)))
                .child(
                    note(
                        kira_ui::controls::Tone::Error,
                        t(cx, msg::FILE_BROKEN_STATUS, &[]),
                    )
                    .truncated(Truncate::End),
                ),
        )
        .delayed_tooltip(tooltip_of(tooltip_card(t(
            cx,
            common::CONFIG_FORM_UNREADABLE_STATUS,
            &[],
        ))));
    mark(testid, el)
        .focus(focus)
        .data("nav-key", key.clone())
        .into_any_element()
}

fn group_row(
    (key, focus): (&SharedString, &FocusHandle),
    name: &str,
    (count, open): (usize, bool),
    selected: bool,
    editor: Option<Entity<InlineEdit>>,
    panel: &gpui::WeakEntity<SidePanel>,
    cx: &App,
) -> AnyElement {
    let (testid, mut el) = row_shelled(
        "script-group".to_owned(),
        RowShell {
            key: key.clone(),
            label: name.to_owned().into(),
            depth: 0,
            has_children: count > 0,
            expanded: open,
            loading: false,
            selected,
            band: None,
        },
        focus,
        Some((panel.clone(), key.to_string())),
        cx,
    );
    el = el.child(icon("folder-library").sized(IconSize::Sm));
    el = match editor {
        // A click in the field must not reach the row, which would take the focus and end the edit.
        Some(editor) => el.child(
            div()
                .id("rename")
                .flex_1()
                .min_w_0()
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(editor),
        ),
        None => {
            let (panel, key) = (panel.clone(), key.to_string());
            el.on_click(move |_, _, cx| {
                panel
                    .update(cx, |this, cx| this.toggle_section_group(&key, cx))
                    .ok();
            })
            .child(
                mark(
                    "script-group-toggle",
                    spacer()
                        .truncated(Truncate::End)
                        .child(text(name.to_owned())),
                )
                .role(Role::Button, name.to_owned()),
            )
        }
    };
    el = el.child(row_line(count.to_string()).flex_none());
    mark(testid, el)
        .focus(focus)
        .data("nav-key", key.clone())
        .data("name", name.to_owned())
        .into_any_element()
}

impl PanelSearch for SidePanel {
    fn search_input(&self) -> &Entity<InputState> {
        &self.search.input
    }

    fn show_field(&mut self, cx: &mut Context<Self>) -> bool {
        self.search.shown = true;
        cx.notify();
        true
    }

    fn typed(&mut self, value: &str, cx: &mut Context<Self>) {
        self.set_query(value, cx);
    }
}

impl Render for SidePanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.preview.is_some() && !cx.has_active_drag() {
            self.preview = None;
        }
        let (rows, draws, empty) = self.rows(cx);
        let live = self
            .store
            .read(cx)
            .runs()
            .iter()
            .any(kira_core::runs::is_live);
        if live != self.tick.is_some() {
            self.tick =
                live.then(|| Interval::new(Duration::from_secs(1), cx, |_, cx| cx.notify()));
        }
        let title = t(cx, common::MODULE_AUTOMATIONS_LABEL, &[]);
        let search = self.search.button(cx).on_press({
            let panel = cx.weak_entity();
            move |window, cx| {
                panel
                    .update(cx, |this, cx| {
                        this.search.toggle(true, window, cx);
                        if !this.search.shown {
                            this.set_query("", cx);
                        }
                        cx.notify();
                    })
                    .ok();
            }
        });
        let add = {
            let panel = cx.weak_entity();
            header_button(
                "automations-add",
                "add",
                t(cx, msg::SCRIPT_NEW_LABEL, &[]),
                None,
                cx,
            )
            .on_press(move |window, cx| {
                let at = window.mouse_position();
                panel
                    .update(cx, |this, cx| {
                        let items = this.new_items("", window, cx);
                        open_menu(window, at, items, cx);
                    })
                    .ok();
            })
        };
        let error = self.error.clone().map(|error| {
            mark(
                "script-error",
                div().child(inline_state(InlineKind::Error).child(text(error))),
            )
        });
        let body: AnyElement = if empty {
            let mut state = empty_state(t(cx, common::SCRIPTS_NONE_EMPTY, &[]))
                .icon("terminal-bash")
                .description(t(cx, msg::PANEL_NONE_EMPTY_HINT, &[]))
                .fill(true);
            if let Some(error) = error {
                state = state.child(error);
            }
            state.into_any_element()
        } else {
            let mut column = v_flex().size_full();
            if let Some(error) = error {
                column = column.child(error);
            }
            column
                .child(spacer().min_h_0().child(self.tree(rows, draws, cx)))
                .into_any_element()
        };
        let body = mark(
            "automations-body",
            div()
                .size_full()
                .on_mouse_down(
                    gpui::MouseButton::Right,
                    cx.listener(|this, event: &gpui::MouseDownEvent, window, cx| {
                        let items = this.new_items("", window, cx);
                        open_menu(window, event.position, items, cx);
                    }),
                )
                .child(body),
        );
        let field = self.search.field("tree-search", cx).filter(|_| !empty);
        let body = v_flex()
            .size_full()
            .child(self.restore.clone())
            .children(field)
            .child(spacer().min_h_0().child(body))
            .child(self.running.clone());
        panel_search(
            div().size_full().child(
                panel("automations-panel", title)
                    .action(search)
                    .action(add)
                    .body(body),
            ),
            cx,
        )
    }
}
