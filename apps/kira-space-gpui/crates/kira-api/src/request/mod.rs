//! What the HTTP and gRPC request tabs share: the tab kind, the environment a tab reads, the head
//! row, and the save flow.

mod find;
mod history;
mod popover;
mod variables;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::marker::PhantomData;
use std::rc::Rc;

use gpui::{
    AnyElement, AnyWindowHandle, App, Context, Global, InteractiveElement as _, IntoElement as _,
    ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, Task, WeakEntity, Window, div, px,
};
use kira_core::actions::{Actions, OpenEnvironments};
use kira_core::dialogs::confirm::{Choice, Question, Tone};
use kira_core::dialogs::context_menu::{Entry, MenuItem};
use kira_core::shortcuts::{ShortcutId, chord};
use kira_core::tabs::{Redraw, TabBadge, TabIcon, TabKind};
use kira_core::text::t;
use kira_core::view::hue::{band, hue};
use kira_core::view::overlays::{OverlayRegistry, open_menu};
use kira_i18n::Arg;
use kira_i18n::format::join_sentences;
use kira_i18n::messages::catalog::{common, studio, workbench};
use kira_query::client::{self, CallError};
use kira_query::error::error_text;
use kira_query::key::Prefix;
use kira_studio::environments::{
    BINDING_ACTIVE, BINDING_OFF, active_environment, environment_name, environment_stem,
    resolve_environment_id,
};
use kira_ui::controls::{
    AlertVariant, BadgeVariant, ButtonSize, ButtonVariant, Tone as UiTone, action_button, alert,
    badge, status_dot,
};
use kira_ui::icon;
use kira_ui::mark::{mark, text};
use kira_ui::overlay::{tooltip_card, tooltip_of};
use kira_ui::tokens::{colours, lengths};
use kira_wire::Json;
use kira_wire::bridge::{
    COLLECTIONS_SERVICE_SET_ENVIRONMENT, CollectionSummary, CollectionsSetEnvironmentArgs,
};
use kira_wire::bridge::{ChosenFile, FILES_SERVICE_CHOOSE_OPEN, FileFilter, FilesChooseOpenArgs};
use kira_wire::model::{Environment, TabRecord};
use serde::Serialize;
use serde::de::DeserializeOwned;

pub(crate) use find::{Find, FindHost};
pub(crate) use history::{ask_clear, cap_note, delete_button};
pub(crate) use popover::{VarPanel, VarPopover};
pub(crate) use variables::{BodySource, Extra, FieldSource, Scope as VarScope, SharedScope};

use crate::environments::{EnvData, ShowsError, report};

/// What a tab view shares with the tab strip and with the other request tabs.
pub(crate) trait RequestView: Render + ShowsError + Sized {
    fn env(&self) -> &EnvData;
    fn env_mut(&mut self) -> &mut EnvData;
    fn tab_id(&self) -> &str;
    fn win_key(&self) -> &str;
    fn window_of(&self) -> AnyWindowHandle;
    fn item_id(&self) -> Option<&str>;
    /// The environment a scratch tab's state names.
    fn stored_environment(&self) -> &str;
    fn store_environment(&mut self, binding: String, window: &mut Window, cx: &mut Context<Self>);
    /// An incognito tab's environment choice, never stored.
    fn override_of(&self) -> Option<&str>;
    fn override_mut(&mut self) -> &mut Option<String>;
    fn panel(&self) -> Option<&VarPanel>;
    fn panel_mut(&mut self) -> &mut Option<VarPanel>;
    fn shown_error(&self) -> Option<&str>;
    /// Every variable the request names, resolved or not.
    fn used_names(&self) -> Vec<String>;
    fn follow_reads(&mut self, window: &mut Window, cx: &mut Context<Self>);
    /// The name to show and whether a save has a target.
    fn close_facts(&self, cx: &App) -> (String, bool);
    /// The save a close asks for: `done` hears whether the request is stored afterwards.
    fn save_then(&mut self, done: Option<async_channel::Sender<bool>>, cx: &mut Context<Self>);
    /// `done` hears whether the request is stored now; `force` drops the conflict check.
    fn write_saved(
        &mut self,
        done: Option<async_channel::Sender<bool>>,
        force: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    );
    /// The request-wide error strip under the toolbars.
    fn error_strip(&self, testid: &'static str) -> Option<AnyElement> {
        let error = self.shown_error()?.to_owned();
        let body = alert(AlertVariant::Error).child(text(error));
        Some(mark(testid, div().child(body)).into_any_element())
    }

    /// Asks for one file; `chosen` runs unless the person cancels.
    fn choose_file(
        &mut self,
        title: String,
        filters: Vec<FileFilter>,
        window: &mut Window,
        cx: &mut Context<Self>,
        chosen: impl FnOnce(&mut Self, ChosenFile, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let args = FilesChooseOpenArgs { title, filters };
        let call = client::call(FILES_SERVICE_CHOOSE_OPEN, (args,), cx);
        cx.spawn_in(window, async move |this, cx| {
            let answer = call.wait().await;
            this.update_in(cx, |this, window, cx| match answer {
                Ok(picked) => {
                    if let Some(file) = picked.file.filter(|_| !picked.canceled) {
                        chosen(this, file, window, cx);
                    }
                }
                Err(error) => {
                    this.show_error(Some(error_text(&error)));
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn clear_error(&mut self) {
        self.show_error(None);
    }

    /// The collection holding the bound item, `""` for a scratch request.
    fn collection_id(&self, cx: &App) -> String {
        let Some(item) = self.item_id() else {
            return String::new();
        };
        self.env()
            .items(cx)
            .iter()
            .find(|i| i.id == item)
            .map(|i| i.collection_id.clone())
            .unwrap_or_default()
    }

    fn environments<'a>(&'a self, cx: &'a App) -> &'a [Environment] {
        self.env().environments(cx)
    }

    fn collection<'a>(&'a self, cx: &'a App) -> Option<&'a CollectionSummary> {
        let id = self.collection_id(cx);
        self.env().collections(cx).iter().find(|c| c.id == id)
    }

    /// What the environment picker shows: off, active or a file stem.
    fn binding(&self, cx: &App) -> String {
        let chosen = self.override_of().map(str::to_owned);
        let Some(item_binding) = self.collection(cx).map(|c| c.environment.clone()) else {
            return chosen.unwrap_or_else(|| self.stored_environment().to_owned());
        };
        let binding = if item_binding.is_empty() {
            BINDING_ACTIVE.to_owned()
        } else {
            item_binding
        };
        chosen.unwrap_or(binding)
    }

    /// The environment the panel and the field hints read.
    fn display_environment(&self, cx: &App) -> String {
        resolve_environment_id(self.environments(cx), &self.binding(cx), None)
    }

    /// The environment a call reads: a collection one passes the app's active one, since the
    /// backend applies the collection's binding.
    fn send_environment(&self, collection_id: &str, cx: &App) -> String {
        let binding = if collection_id.is_empty() {
            self.stored_environment()
        } else {
            BINDING_ACTIVE
        };
        resolve_environment_id(self.environments(cx), binding, self.override_of())
    }

    /// The colour of the environment in use, by its theme name.
    fn environment_colour(&self, cx: &App) -> Option<String> {
        let id = self.display_environment(cx);
        self.environments(cx)
            .iter()
            .find(|e| e.id == id)
            .map(|e| e.color.clone())
            .filter(|c| !c.is_empty())
    }

    /// The display name of an environment binding that is a file stem.
    fn environment_label(&self, stem: &str, cx: &App) -> String {
        self.environments(cx)
            .iter()
            .find(|e| environment_stem(e) == stem)
            .map_or_else(|| environment_name(stem).to_owned(), |e| e.name.clone())
    }

    fn select_binding(&mut self, binding: String, window: &mut Window, cx: &mut Context<Self>) {
        let private = is_private(self.tab_id());
        if private && binding == BINDING_ACTIVE {
            *self.override_mut() = None;
        } else if private && binding == BINDING_OFF {
            *self.override_mut() = Some(binding);
        } else if let Some(collection) = self.collection(cx).map(|c| c.id.clone()) {
            *self.override_mut() = None;
            let call = client::call(
                COLLECTIONS_SERVICE_SET_ENVIRONMENT,
                (CollectionsSetEnvironmentArgs {
                    collection_id: collection,
                    binding,
                },),
                cx,
            );
            report(call, cx);
        } else {
            *self.override_mut() = None;
            self.store_environment(binding, window, cx);
        }
        self.follow_reads(window, cx);
        cx.notify();
    }

    fn environment_picker(&self, cx: &mut Context<Self>) -> AnyElement {
        let binding = self.binding(cx);
        let shown = match binding.as_str() {
            BINDING_OFF => t(cx, common::FIELD_NO_ENVIRONMENT_OPTION, &[]),
            BINDING_ACTIVE => {
                let active = self.display_environment(cx);
                if active.is_empty() {
                    t(cx, common::FIELD_NO_ENVIRONMENT_OPTION, &[])
                } else {
                    self.environment_label(&active, cx)
                }
            }
            stem => self.environment_label(stem, cx),
        };
        let view = cx.weak_entity();
        action_button("api-environment-select")
            .icon("server-environment")
            .label(shown)
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::Kira)
            .data("value", binding)
            .on_press(move |window, cx| {
                let at = window.mouse_position();
                let Some(items) = view.update(cx, |view, cx| view.environment_menu(cx)).ok() else {
                    return;
                };
                open_menu(window, at, items, cx);
            })
            .into_any_element()
    }

    fn environment_menu(&self, cx: &mut Context<Self>) -> Vec<MenuItem> {
        let weak = cx.weak_entity();
        let choose = |view: &mut Self, binding: String, cx: &mut Context<Self>| {
            let (handle, weak) = (view.window_of(), cx.weak_entity());
            cx.defer(move |cx| {
                handle
                    .update(cx, |_, window, cx| {
                        weak.update(cx, |view, cx| view.select_binding(binding, window, cx))
                            .ok();
                    })
                    .ok();
            });
        };
        let radio = |testid: &'static str, value: &str, label: &str, swatch| {
            crate::environments::radio(testid, value, label, swatch, &weak, choose)
        };
        let active = match active_environment(self.environments(cx)) {
            Some(e) => t(
                cx,
                workbench::ENVIRONMENTS_PICKER_ACTIVE_OPTION,
                &[("name", e.name.as_str().into())],
            ),
            None => t(cx, workbench::ENVIRONMENTS_PICKER_NONE_ACTIVE_OPTION, &[]),
        };
        let mut rows = vec![
            radio(
                "api-environment-option-off",
                BINDING_OFF,
                &t(cx, common::FIELD_NO_ENVIRONMENT_OPTION, &[]),
                None,
            ),
            radio(
                "api-environment-option-active",
                BINDING_ACTIVE,
                &active,
                None,
            ),
        ];
        rows.extend(self.environments(cx).iter().map(|e| {
            radio(
                "api-environment-option",
                &e.id,
                &e.name,
                Some(e.color.clone()),
            )
        }));
        let mut items = crate::environments::radios("environment", Some(self.binding(cx)), rows);
        let collection = self.collection_id(cx);
        let window = self.window_of();
        items.push(MenuItem::Separator);
        items.push(MenuItem::Item {
            entry: Entry {
                id: "manage".into(),
                test_id: Some("api-environment-manage".into()),
                label: t(cx, workbench::ENVIRONMENTS_MANAGE_LABEL, &[]).into(),
                icon: Some("settings-gear".into()),
                ..Entry::default()
            },
            danger: false,
            shortcut: Some(ShortcutId::AppEnvironments),
            run: Rc::new(move |cx: &mut App| {
                let open = OpenEnvironments {
                    collection_id: Some(collection.clone()).filter(|c| !c.is_empty()),
                };
                Actions::run(open, window, cx);
            }),
        });
        items
    }

    /// Tells the tab strip about the draft and its environment colour.
    fn publish_marks(&self, dirty: bool, cx: &mut Context<Self>) {
        let colour = self.environment_colour(cx);
        let tab_id = self.tab_id().to_owned();
        let shared = cx.default_global::<Shared>();
        let was = (
            shared.dirty.contains(&tab_id),
            shared.colours.get(&tab_id).map(ToString::to_string),
        );
        if was == (dirty, colour.clone()) {
            return;
        }
        if dirty {
            shared.dirty.insert(tab_id.clone());
        } else {
            shared.dirty.remove(&tab_id);
        }
        match colour {
            Some(c) => shared.colours.insert(tab_id, c.into()),
            None => shared.colours.remove(&tab_id),
        };
    }

    /// The title row. `prefix` names the protocol's test ids.
    fn head_row(&self, parts: Head<Self>, cx: &mut Context<Self>) -> AnyElement {
        let Head {
            prefix,
            glyph: glyph_name,
            title,
            chip,
            dirty,
            unresolved,
            save_off,
            save,
        } = parts;
        let id = |part: &str| SharedString::from(format!("{prefix}-{part}"));
        let tint = self.environment_colour(cx).and_then(|name| {
            let (rest, _) = band(&name)?;
            Some((hue(&name)?, rest, name))
        });
        let mut head = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(lengths::S_3))
            .px(px(lengths::S_3))
            .h(px(lengths::BAR_H));
        let mut glyph = div().flex_none().child(icon(glyph_name));
        if let Some((colour, rest, _)) = &tint {
            head = head.bg(rest.hsla());
            glyph = glyph.text_color(colour.hsla());
        }
        head = head
            .child(glyph)
            .child(mark(
                id("request-target"),
                div().min_w_0().truncate().child(text(title)),
            ))
            .children(chip);
        if dirty {
            let label = t(cx, common::STATE_UNSAVED_CHANGES_STATUS, &[]);
            head = head.child(mark(
                id("dirty"),
                div().child(status_dot(UiTone::Warn, false, Some(label.into()))),
            ));
        }
        if let Some((count, hint)) = unresolved {
            let count = [("count", Arg::from(count as i64))];
            let label = t(cx, common::UNRESOLVED_LABEL, &count);
            let view = cx.weak_entity();
            head = head.child(
                action_button(id("unresolved-chip"))
                    .icon("warning")
                    .label(label)
                    .variant(ButtonVariant::Toolbar)
                    .size(ButtonSize::Kira)
                    .tone(UiTone::Warn)
                    .tooltip(tooltip_card(hint))
                    .on_press(move |window, cx| {
                        let at = window.mouse_position();
                        view.update(cx, |view, cx| view.toggle_variables(at, cx))
                            .ok();
                    }),
            );
        }
        if is_private(self.tab_id()) {
            head = head.child(
                badge(id("incognito-chip"))
                    .label(t(cx, studio::TABS_INCOGNITO_LABEL, &[]))
                    .variant(BadgeVariant::Info),
            );
        }
        let view = cx.weak_entity();
        let save_label = t(cx, common::ACTION_SAVE_LABEL, &[]);
        head = head.child(div().flex_1()).child(
            action_button(id("save"))
                .icon("save")
                .label(save_label.clone())
                .variant(ButtonVariant::Toolbar)
                .size(ButtonSize::Kira)
                .disabled(save_off)
                .tooltip(tooltip_card(save_label).shortcut(chord(ShortcutId::FormSave, cx)))
                .on_press(move |window, cx| {
                    view.update(cx, |view, cx| save(view, window, cx)).ok();
                }),
        );
        let hue = tint.map_or_else(String::new, |(_, _, name)| name);
        mark("view-head", head).data("hue", hue).into_any_element()
    }
}

/// A button press that runs `run` on the view.
pub(crate) fn pressed<V: 'static>(
    view: WeakEntity<V>,
    run: fn(&mut V, &mut Window, &mut Context<V>),
) -> impl Fn(&mut Window, &mut App) + 'static {
    move |window, cx| {
        view.update(cx, |view, cx| run(view, window, cx)).ok();
    }
}

/// What the head row shows.
pub(crate) struct Head<V> {
    pub prefix: &'static str,
    pub glyph: &'static str,
    pub title: String,
    pub chip: Option<AnyElement>,
    pub dirty: bool,
    pub unresolved: Option<(usize, String)>,
    pub save_off: bool,
    pub save: fn(&mut V, &mut Window, &mut Context<V>),
}

/// A status chip: `tone` colours it, `meaning` is its tooltip.
pub(crate) fn tone_chip(
    testid: &'static str,
    tone: &'static str,
    label: String,
    meaning: String,
) -> AnyElement {
    let colour = match tone {
        "ok" => colours::OK,
        "info" => colours::INFO,
        "warn" => colours::WARN,
        _ => colours::ERROR,
    };
    let chip = div()
        .id(SharedString::from(format!("{testid}-chip")))
        .text_color(colour.hsla())
        .child(text(label))
        .tooltip(tooltip_of(tooltip_card(SharedString::from(meaning))));
    mark(testid, chip).data("tone", tone).into_any_element()
}

/// A toolbar row.
pub(crate) fn bar_row() -> gpui::Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(lengths::S_3))
        .px(px(lengths::S_3))
        .h(px(lengths::BAR_H))
        .border_b_1()
        .border_color(colours::BORDER.hsla())
}

/// What the strip, the close question and the saved tabs read about each request view.
#[derive(Default)]
pub(crate) struct Shared {
    views: HashMap<String, Rc<dyn Closing>>,
    dirty: HashSet<String>,
    colours: HashMap<String, SharedString>,
    /// Ops in flight, cancelled when their tab closes.
    pub(crate) running: HashMap<String, String>,
}

impl Global for Shared {}

impl Shared {
    pub(crate) fn watch_view<V: RequestView>(tab_id: &str, view: WeakEntity<V>, cx: &mut App) {
        cx.default_global::<Shared>()
            .views
            .insert(tab_id.to_owned(), Rc::new(view));
    }
}

pub(crate) trait Closing {
    fn facts(&self, cx: &mut App) -> Option<(String, bool)>;
    fn save(&self, done: async_channel::Sender<bool>, cx: &mut App);
}

impl<V: RequestView> Closing for WeakEntity<V> {
    fn facts(&self, cx: &mut App) -> Option<(String, bool)> {
        self.update(cx, |view, cx| view.close_facts(cx)).ok()
    }

    fn save(&self, done: async_channel::Sender<bool>, cx: &mut App) {
        self.update(cx, |view, cx| view.save_then(Some(done), cx))
            .ok();
    }
}

thread_local! {
    /// The private tabs. Not a global: `persisted` is told no context.
    static PRIVATE: RefCell<HashSet<String>> = RefCell::default();
}

pub(crate) fn is_private(tab_id: &str) -> bool {
    PRIVATE.with_borrow(|set| set.contains(tab_id))
}

pub(crate) fn set_private(tab_id: &str, private: bool) {
    PRIVATE.with_borrow_mut(|set| {
        if private {
            set.insert(tab_id.to_owned());
        } else {
            set.remove(tab_id);
        }
    });
}

/// The stored request changed since it was read: overwrite it or leave it.
pub(crate) fn confirm_overwrite<V: RequestView>(
    view: WeakEntity<V>,
    message: String,
    done: Option<async_channel::Sender<bool>>,
    window: &mut Window,
    cx: &mut App,
) {
    let Some(dialog) =
        OverlayRegistry::of(window.window_handle().window_id(), cx).map(|o| o.confirm)
    else {
        return;
    };
    let body = t(cx, studio::COMMON_OVERWRITE_CONFIRM_BODY, &[]);
    let question = Question {
        title: t(cx, studio::COMMON_OVERWRITE_CONFIRM_TITLE, &[]),
        message: join_sentences(&[&message, &body]),
        confirm_label: t(cx, common::ACTION_OVERWRITE_LABEL, &[]),
        tone: Tone::Danger,
        secondary_label: String::new(),
        run: None,
    };
    let handle = window.window_handle();
    dialog.update(cx, |dialog, cx| {
        dialog.ask(
            question,
            move |choice, cx| {
                if choice != Choice::Confirm {
                    if let Some(done) = done {
                        done.try_send(false).ok();
                    }
                    return;
                }
                handle
                    .update(cx, |_, window, cx| {
                        view.update(cx, |view, cx| view.write_saved(done, true, window, cx))
                            .ok();
                    })
                    .ok();
            },
            cx,
        );
    });
}

/// Waits for a save: `stored` runs on success, a conflict asks, any other failure shows.
pub(crate) fn settle_write<V: RequestView, R: DeserializeOwned + 'static>(
    call: client::Call<R>,
    stored: impl FnOnce(&mut V, &mut Context<V>) + 'static,
    done: Option<async_channel::Sender<bool>>,
    window: &mut Window,
    cx: &mut Context<V>,
) {
    let handle = window.window_handle();
    cx.spawn(async move |this, cx| {
        let answer = call.wait().await;
        let ok = answer.is_ok();
        let refused = this.update(cx, |view, cx| match answer {
            Ok(_) => {
                stored(view, cx);
                view.clear_error();
                client::invalidate(&Prefix::service("CollectionsService"), cx);
                cx.notify();
                None
            }
            Err(error) => Some(error),
        });
        match refused {
            Ok(Some(CallError::Remote(error))) if error.code == "E_CONFLICT" => {
                handle
                    .update(cx, |_, window, cx| {
                        confirm_overwrite(this, error.message, done, window, cx);
                    })
                    .ok();
                return;
            }
            Ok(Some(error)) => {
                this.update(cx, |view, cx| {
                    view.show_error(Some(error_text(&error)));
                    cx.notify();
                })
                .ok();
            }
            _ => {}
        }
        if let Some(done) = done {
            done.send(ok).await.ok();
        }
    })
    .detach();
}

/// The stored state of one protocol's tab.
pub(crate) trait RequestDoc: Default + Serialize + DeserializeOwned + 'static {
    const KIND: &'static str;
    const ICON: &'static str;
    fn settle(self) -> Self {
        self
    }
    fn unbind(&mut self);
    fn title_of(state: &Json, cx: &App) -> String;
}

pub(crate) fn state_of<D: RequestDoc>(stored: &Json) -> Option<D> {
    let state: D = serde_json::from_value(stored.clone()).ok()?;
    Some(state.settle())
}

pub(crate) fn json_of<D: RequestDoc>(state: &D) -> Json {
    serde_json::to_value(state).unwrap_or_default()
}

pub(crate) struct RequestKind<D>(pub(crate) PhantomData<D>);

impl<D: RequestDoc> TabKind for RequestKind<D> {
    fn kind(&self) -> &'static str {
        D::KIND
    }

    fn parse(&self, stored: Json) -> Option<Json> {
        state_of::<D>(&stored).map(|s| json_of(&s))
    }

    fn default_state(&self) -> Json {
        json_of(&D::default())
    }

    fn duplicate(&self, tab: &TabRecord) -> Json {
        let mut state = state_of::<D>(&tab.state).unwrap_or_default();
        state.unbind();
        json_of(&state)
    }

    fn title(&self, tab: &TabRecord, cx: &App) -> SharedString {
        D::title_of(&tab.state, cx).into()
    }

    fn icon(&self, _: &TabRecord, _: &App) -> TabIcon {
        TabIcon::Named(D::ICON.into())
    }

    fn is_dirty(&self, tab_id: &str, cx: &App) -> bool {
        !is_private(tab_id)
            && cx
                .try_global::<Shared>()
                .is_some_and(|s| s.dirty.contains(tab_id))
    }

    fn has_close_question(&self) -> bool {
        true
    }

    fn confirm_close(&self, tab_id: &str, cx: &mut App) -> Option<Task<bool>> {
        let view = cx.try_global::<Shared>()?.views.get(tab_id)?.clone();
        let window = cx.active_window()?;
        let dialog = OverlayRegistry::of(window.window_id(), cx)?.confirm;
        let (name, bound) = view.facts(cx)?;
        let body = if bound {
            studio::API_TAB_CLOSE_MODIFIED_BODY
        } else {
            studio::API_TAB_CLOSE_UNSAVED_BODY
        };
        let question = Question {
            title: t(cx, studio::API_TAB_CLOSE_TITLE, &[("name", name.into())]),
            message: t(cx, body, &[]),
            confirm_label: t(cx, common::ACTION_SAVE_LABEL, &[]),
            tone: Tone::Primary,
            secondary_label: t(cx, common::ACTION_DISCARD_LABEL, &[]),
            run: None,
        };
        let (answer, closed) = async_channel::bounded::<bool>(1);
        dialog.update(cx, |dialog, cx| {
            dialog.ask(
                question,
                move |choice, cx| match choice {
                    Choice::Secondary => {
                        answer.try_send(true).ok();
                    }
                    Choice::Confirm => view.save(answer, cx),
                    Choice::Cancel => {
                        answer.try_send(false).ok();
                    }
                },
                cx,
            );
        });
        Some(cx.spawn(async move |_| closed.recv().await.unwrap_or(false)))
    }

    fn drop_resources(&self, tab_id: &str, cx: &mut App) {
        set_private(tab_id, false);
        if !cx.has_global::<Shared>() {
            return;
        }
        let shared = cx.global_mut::<Shared>();
        shared.views.remove(tab_id);
        shared.dirty.remove(tab_id);
        shared.colours.remove(tab_id);
        if let Some(op) = shared.running.remove(tab_id) {
            kira_studio::data::cancel(&op, cx);
        }
    }

    fn module(&self) -> Option<&'static str> {
        Some("api")
    }

    fn persisted(&self, tab: &TabRecord) -> bool {
        !is_private(&tab.id)
    }

    fn incognito(&self, tab_id: &str, _: &App) -> bool {
        is_private(tab_id)
    }

    fn rail_colour(&self, tab: &TabRecord, cx: &App) -> Option<SharedString> {
        cx.try_global::<Shared>()?.colours.get(&tab.id).cloned()
    }

    fn watch(&self, redraw: Redraw, cx: &mut App) -> Vec<Subscription> {
        vec![cx.observe_global::<Shared>(move |cx| redraw(cx))]
    }

    fn badge(&self, tab: &TabRecord, cx: &App) -> Option<TabBadge> {
        is_private(&tab.id).then(|| TabBadge {
            icon: "eye-closed".into(),
            tooltip: t(cx, studio::API_COMMON_INCOGNITO_CHIP_TOOLTIP, &[]).into(),
        })
    }
}
