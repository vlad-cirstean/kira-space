//! The request dialogs of one window: save as, import curl, copy as curl and the dynamic values.

use crate::request::filter_input;
use kira_core::dialogs::confirm::Tone as SubmitTone;
use kira_core::view::dialog_host::{framed, primary_button, run_later, submits};
use kira_ui::Space;
use kira_ui::controls::error_alert;
use kira_ui::controls::muted;
use kira_ui::controls::{BadgeVariant, badge, data_of, muted_sm};
use kira_ui::layout::row;
use kira_ui::list::list_row;
use kira_ui::overlay::Dialog;
use std::cell::Cell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, AnyView, App, AppContext as _, ClipboardItem, Context, Entity, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Subscription, Task, WeakEntity, Window,
    div,
};
use gpui_component::IndexPath;
use gpui_component::input::{InputEvent, InputState, TextareaState};
use gpui_component::searchable_list::SearchableVec;
use gpui_component::select::SelectState;
use kira_core::behaviour::query::matches_query;
use kira_core::clock::Clock;
use kira_core::log;
use kira_core::per_window::PerWindow;
use kira_core::slices::SliceWindow;
use kira_core::tabs::store::TabsStore;
use kira_core::text::t;
use kira_core::timer::Debounce;
use kira_core::view::dialog_host::{DialogHost, DialogView};
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, studio};
use kira_query::client::{self, CallError, Keep};
use kira_query::key::{Key, Prefix};
use kira_query::query::Query;
use kira_studio::api::dynamic::{FAKE_NAMES, generate};
use kira_studio::api::request::{BodyMode, HttpState, default_content_type};
use kira_ui::KiraStyle as _;
use kira_ui::controls::{AlertVariant, ButtonVariant, action_button, alert};
use kira_ui::forms::{
    Choice, InputSize, SelectSize, field, form_input, form_select, form_textarea, search_field,
};
use kira_ui::mark::{mark, text};
use kira_ui::overlay::DialogSize;
use kira_wire::bridge::{
    COLLECTIONS_SERVICE_CREATE_GRPC_ITEM, COLLECTIONS_SERVICE_CREATE_ITEM,
    COLLECTIONS_SERVICE_LIST, CollectionsCreateGrpcItemArgs, CollectionsCreateItemArgs,
    CollectionsTree, GRPC_HISTORY_SERVICE_ADOPT, GrpcHistoryAdoptArgs,
    RESPONSE_HISTORY_SERVICE_ADOPT, ResponseHistoryAdoptArgs, VARIABLES_SERVICE_LIST,
    VariablesScopeArgs,
};
use kira_wire::model::{SavedGrpcRequest, SavedRequest, VariableScope};
use kira_wire::prepared;

use super::send::{Resolved, resolve_request};
use crate::curl::{CurlWarning, ParsedCurl, WarningKind, parse_curl, to_curl};
use crate::environments::VariableKey;
use crate::tabs;
use kira_core::behaviour::action::{AsyncAction, held};
use kira_core::view::reveal::{Ask, GRACE, Revealed, Reveals, reveal};

pub(super) const PREVIEW_DELAY_MS: u64 = 250;

/// The open request dialog, whichever of the four it is.
pub(crate) struct RequestDialog {
    view: AnyView,
    /// Whether the dialog is the top layer; it alone answers Escape.
    top: Rc<Cell<bool>>,
    _subscription: Subscription,
}

impl Render for RequestDialog {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.view.clone()
    }
}

impl DialogView for RequestDialog {
    fn set_top(&mut self, top: bool) {
        self.top.set(top);
    }
}

type Host = DialogHost<RequestDialog>;

#[derive(Default)]
struct Hosts(Option<Entity<Host>>);

pub(crate) fn host_of(key: &str, window: &mut Window, cx: &mut App) -> Entity<Host> {
    let slot = PerWindow::<Hosts>::of(key, cx, |_| Hosts::default());
    if let Some(host) = &slot.read(cx).0 {
        return host.clone();
    }
    let host = cx.new(|cx| Host::new(window, cx));
    slot.update(cx, |slot, _| slot.0 = Some(host.clone()));
    host
}

pub(super) fn show<V: Render>(
    key: &str,
    build: impl FnOnce(Frame, &mut Window, &mut Context<V>) -> V,
    window: &mut Window,
    cx: &mut App,
) {
    host_of(key, window, cx).update(cx, |host, cx| {
        host.open(
            |host, window, cx| {
                let top = Rc::new(Cell::new(true));
                let frame = Frame {
                    host,
                    top: top.clone(),
                };
                let view = cx.new(|cx| build(frame, window, cx));
                let subscription = cx.observe(&view, |_, _, cx| cx.notify());
                RequestDialog {
                    view: view.into(),
                    top,
                    _subscription: subscription,
                }
            },
            window,
            cx,
        );
    });
}

#[derive(Clone)]
pub(super) struct Frame {
    host: WeakEntity<Host>,
    top: Rc<Cell<bool>>,
}

impl Frame {
    pub(super) fn close(&self, window: &mut Window, cx: &mut App) {
        let host = self.host.clone();
        window.defer(cx, move |window, cx| {
            host.update(cx, |host, cx| host.close(window, cx)).ok();
        });
    }

    pub(super) fn dialog<V: 'static>(
        &self,
        testid: &'static str,
        title: String,
        cx: &mut Context<V>,
    ) -> kira_ui::overlay::Dialog {
        let frame = self.clone();
        framed(testid, title, cx)
            .top(self.top.get())
            .on_close(move |window, cx| frame.close(window, cx))
    }
}

/// The request a save-as stores.
pub(crate) enum Draft {
    Http(Box<SavedRequest>),
    Grpc(Box<SavedGrpcRequest>),
}

/// Binds the tab to the row a save-as made.
type Bind = Rc<dyn Fn(String, String, &mut Window, &mut App)>;

pub(crate) struct SaveAs {
    /// The tab being saved: what it recorded as a scratch request follows it.
    pub tab_id: String,
    pub draft: Draft,
    pub name: String,
    pub bind: Bind,
    pub done: Option<async_channel::Sender<bool>>,
}

pub(crate) fn open_save(key: &str, save: SaveAs, window: &mut Window, cx: &mut App) {
    show(
        key,
        |frame, window, cx| SaveDialog::new(frame, save, window, cx),
        window,
        cx,
    );
}

pub(crate) fn open_import(key: &str, tabs: Entity<TabsStore>, window: &mut Window, cx: &mut App) {
    open_import_with(key, tabs, String::new(), window, cx);
}

fn open_import_with(
    key: &str,
    tabs: Entity<TabsStore>,
    seed: String,
    window: &mut Window,
    cx: &mut App,
) {
    show(
        key,
        |frame, window, cx| ImportDialog::new(frame, tabs, seed, window, cx),
        window,
        cx,
    );
}

/// A new request tab holding a prepared command. One that does not parse is left in the import
/// dialog, text kept.
pub(crate) fn open_prepared_curl(
    item: prepared::Item,
    win: &SliceWindow,
    window: &mut Window,
    cx: &mut App,
) {
    win.stores
        .mode
        .update(cx, |mode, cx| mode.set_mode("api", cx));
    let tabs = win.stores.tabs.clone();
    match parse_curl(&item.text) {
        Ok(parsed) => open_parsed(&tabs, &parsed, cx),
        Err(_) => open_import_with(&win.key, tabs, item.text, window, cx),
    }
}

fn open_parsed(tabs: &Entity<TabsStore>, parsed: &ParsedCurl, cx: &mut App) {
    let mut state = HttpState::default();
    state.load(&parsed.request);
    let state = serde_json::to_value(&state).unwrap_or_default();
    tabs::open(tabs, tabs::HTTP, state, cx);
}

pub(crate) fn open_dynamic_values(key: &str, window: &mut Window, cx: &mut App) {
    show(key, DynamicDialog::new, window, cx);
}

pub(super) fn open_copy(key: &str, copy: CopySource, window: &mut Window, cx: &mut App) {
    show(
        key,
        |frame, window, cx| CopyDialog::new(frame, copy, window, cx),
        window,
        cx,
    );
}

struct SaveDialog {
    frame: Frame,
    save: SaveAs,
    name: Entity<InputState>,
    tree: Option<Query<CollectionsTree>>,
    target: Entity<SelectState<SearchableVec<Choice>>>,
    /// The places the select lists, in its order.
    places: Vec<Target>,
    saving: AsyncAction,
    saved: bool,
    _subscriptions: Vec<Subscription>,
}

/// A place a request can go: its collection, its folder and the shown path.
struct Target {
    collection: String,
    folder: Option<String>,
    label: String,
}

fn targets(tree: &CollectionsTree, root: &str) -> Vec<Target> {
    let mut out = Vec::new();
    for collection in &tree.collections {
        out.push(Target {
            collection: collection.id.clone(),
            folder: None,
            label: format!("{} / {root}", collection.name),
        });
        let mut pending: Vec<(Option<&str>, String)> = vec![(None, collection.name.clone())];
        while let Some((parent, path)) = pending.pop() {
            for item in tree.items.iter().filter(|i| {
                i.collection_id == collection.id
                    && i.kind == "folder"
                    && i.parent_id.as_deref() == parent
            }) {
                let label = format!("{path} / {}", item.name);
                out.push(Target {
                    collection: collection.id.clone(),
                    folder: Some(item.id.clone()),
                    label: label.clone(),
                });
                pending.push((Some(item.id.as_str()), label));
            }
        }
    }
    out
}

impl SaveDialog {
    fn new(frame: Frame, save: SaveAs, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let initial = save.name.clone();
        let name = cx.new(|cx| InputState::new(window, cx).default_value(initial));
        let tree = Key::new(COLLECTIONS_SERVICE_LIST, &[(); 0])
            .ok()
            .map(|key| Query::new(&key, Keep::WhileOpen, cx));
        let target = cx
            .new(|cx| SelectState::new(SearchableVec::new(Vec::<Choice>::new()), None, window, cx));
        let mut subscriptions: Vec<Subscription> = tree.iter().map(|q| q.observe(cx)).collect();

        subscriptions.push(cx.subscribe_in(
            &name,
            window,
            |this, _, event, window, cx| match event {
                InputEvent::Change => cx.notify(),
                InputEvent::PressEnter { .. } => this.submit(window, cx),
                _ => {}
            },
        ));
        // A dialog dismissed by any path tells the waiting close question.
        subscriptions.push(cx.on_release(|this: &mut Self, _| {
            if let Some(done) = this.save.done.take() {
                done.try_send(this.saved).ok();
            }
        }));
        Self {
            frame,
            save,
            name,
            tree,
            target,
            places: Vec::new(),
            saving: AsyncAction::default(),
            saved: false,
            _subscriptions: subscriptions,
        }
    }

    /// Lists the tree as it arrives, keeping the picked place.
    fn sync_places(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tree) = self.tree.as_ref().and_then(|q| q.state(cx).data) else {
            return;
        };
        let root = t(cx, studio::API_SAVE_REQUEST_COLLECTION_ROOT_OPTION, &[]);
        let places = targets(tree, &root);
        if places
            .iter()
            .map(|p| &p.label)
            .eq(self.places.iter().map(|p| &p.label))
        {
            return;
        }
        let choices: Vec<Choice> = places
            .iter()
            .map(|p| Choice(p.label.clone().into()))
            .collect();
        let row = (!places.is_empty()).then(|| IndexPath::default().row(0));
        let row = self.target.read(cx).selected_index(cx).or(row);
        self.places = places;
        self.target.update(cx, |state, cx| {
            state.set_items(SearchableVec::new(choices), window, cx);
            state.set_selected_index(row, window, cx);
        });
    }

    fn place(&self, cx: &App) -> Option<&Target> {
        let at = self.target.read(cx).selected_index(cx)?;
        self.places.get(at.row)
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.name.read(cx).value().trim().to_owned();
        let Some((collection_id, parent_id)) = self
            .place(cx)
            .map(|p| (p.collection.clone(), p.folder.clone()))
        else {
            return;
        };
        if name.is_empty() || self.saving.pending() {
            return;
        }
        let call = match &self.save.draft {
            Draft::Http(request) => client::call(
                COLLECTIONS_SERVICE_CREATE_ITEM,
                (CollectionsCreateItemArgs {
                    collection_id,
                    parent_id,
                    kind: "request".to_owned(),
                    name: name.clone(),
                    request: Some((**request).clone()),
                },),
                cx,
            ),
            Draft::Grpc(request) => client::call(
                COLLECTIONS_SERVICE_CREATE_GRPC_ITEM,
                (CollectionsCreateGrpcItemArgs {
                    collection_id,
                    parent_id,
                    name: name.clone(),
                    request: Some((**request).clone()),
                },),
                cx,
            ),
        };
        // The row is made whether or not the dialog is still up: its tab binds and the close
        // question hears of it either way.
        let (bind, done) = (self.save.bind.clone(), self.save.done.take());
        let (tab_id, grpc) = (
            self.save.tab_id.clone(),
            matches!(self.save.draft, Draft::Grpc(_)),
        );
        let (this, handle) = (cx.weak_entity(), window.window_handle());
        self.saving.run_in(
            window,
            cx,
            |this| &mut this.saving,
            move |cx| {
                let work = cx.spawn(async move |_, cx| {
                    let id = call.wait().await?.id;
                    // Before the tab binds, so its history reads under the item. Best effort: the
                    // request is saved either way.
                    let adopt = cx.update(|cx| adopt_history(grpc, tab_id, id.clone(), cx));
                    if let Err(error) = adopt.await {
                        log::warn(
                            "api-save",
                            "history did not follow the request",
                            Some(&error),
                        );
                    }
                    Ok(id)
                });
                held(cx, work, move |result, cx| match result {
                    Ok(id) => {
                        client::invalidate(&Prefix::service("CollectionsService"), cx);
                        handle
                            .update(cx, |_, window, cx| bind(id.clone(), name, window, cx))
                            .ok();
                        if let Some(done) = done {
                            done.try_send(true).ok();
                        }
                    }
                    // A dialog still up can save again. Else `done` drops, read as not saved.
                    Err(_) => {
                        this.update(cx, |this, _| this.save.done = done).ok();
                    }
                })
            },
            |_, this, window, cx| {
                this.saved = true;
                this.frame.close(window, cx);
            },
        );
    }
}

/// Files what the scratch tab recorded under its new item.
fn adopt_history(
    grpc: bool,
    tab_id: String,
    item_id: String,
    cx: &mut App,
) -> Task<Result<(), CallError>> {
    if grpc {
        let args = GrpcHistoryAdoptArgs { tab_id, item_id };
        let call = client::call(GRPC_HISTORY_SERVICE_ADOPT, (args,), cx);
        cx.spawn(async move |_| call.wait().await.map(drop))
    } else {
        let args = ResponseHistoryAdoptArgs { tab_id, item_id };
        let call = client::call(RESPONSE_HISTORY_SERVICE_ADOPT, (args,), cx);
        cx.spawn(async move |_| call.wait().await.map(drop))
    }
}

impl Render for SaveDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_places(window, cx);
        let empty_name = self.name.read(cx).value().trim().is_empty();
        let title = t(cx, studio::API_SAVE_REQUEST_TITLE, &[]);
        let name_label = t(cx, common::FIELD_NAME_LABEL, &[]);
        let mut name = field(name_label.clone())
            .child(form_input("save-request-name", &self.name).label(name_label));
        if empty_name {
            let error = t(cx, studio::API_SAVE_REQUEST_NAME_REQUIRED_ERROR, &[]);
            name = name.error_at("save-request-name-error", error);
        }
        let mut view = self
            .frame
            .dialog("save-request-dialog", title, cx)
            .close_testid("save-request-close")
            .body(name);
        if self.places.is_empty() {
            let note = t(cx, studio::API_SAVE_REQUEST_NO_TARGET_BODY, &[]);
            let warn = alert(AlertVariant::Warn).child(div().child(text(note)));
            view = view.body(mark("save-request-no-target", div().child(warn)));
        } else {
            let listed: Vec<SharedString> =
                self.places.iter().map(|p| p.label.clone().into()).collect();
            let target_label = t(cx, studio::API_SAVE_REQUEST_TARGET_LABEL, &[]);
            view = view.body(field(target_label.clone()).child(form_select(
                "save-request-target",
                &self.target,
                target_label,
                SelectSize::KiraLg,
                false,
                false,
                &listed,
            )));
        }
        let error = self.saving.error().map(str::to_owned);
        view = error_alert("save-request-error", error)
            .into_iter()
            .fold(view, Dialog::body);
        let this = cx.weak_entity();
        let label = t(cx, common::ACTION_SAVE_LABEL, &[]);
        let save = primary_button("save-request-submit", label, SubmitTone::Primary)
            .disabled(self.places.is_empty())
            .pending(self.saving.pending())
            .on_press(move |window, cx| {
                this.update(cx, |this, cx| this.submit(window, cx)).ok();
            });
        submits(view.footer(save), Self::submit, cx)
    }
}

fn summary(parsed: &ParsedCurl, cx: &App) -> String {
    let request = &parsed.request;
    let mut parts = vec![request.method.clone()];
    parts.push(if request.url.is_empty() {
        t(cx, studio::API_CURL_SUMMARY_NO_URL_LABEL, &[])
    } else {
        match ::url::Url::parse(&request.url) {
            Ok(u) if u.host_str().is_some() => {
                let host = u.host_str().unwrap_or_default();
                match u.port() {
                    Some(port) => format!("{host}:{port}{}", u.path()),
                    None => format!("{host}{}", u.path()),
                }
            }
            _ => request.url.clone(),
        }
    });
    let mut state = HttpState::default();
    state.load(request);
    if !state.headers.is_empty() {
        let count = [("count", Arg::from(state.headers.len() as i64))];
        parts.push(t(cx, studio::API_CURL_SUMMARY_HEADERS_LABEL, &count));
    }
    let body = match state.body_mode {
        BodyMode::None => None,
        BodyMode::Raw => Some(t(cx, studio::API_CURL_SUMMARY_RAW_BODY_LABEL, &[])),
        BodyMode::Code => {
            let language = match state.code_language.as_str() {
                "javascript" => "JavaScript",
                "html" => "HTML",
                "xml" => "XML",
                _ => "JSON",
            };
            let args = [("language", Arg::from(language))];
            Some(t(cx, studio::API_CURL_SUMMARY_CODE_BODY_LABEL, &args))
        }
        BodyMode::Urlencoded => Some(t(cx, studio::API_CURL_SUMMARY_FORM_BODY_LABEL, &[])),
        BodyMode::Formdata => Some(t(cx, studio::API_CURL_SUMMARY_MULTIPART_BODY_LABEL, &[])),
        BodyMode::File => Some(t(cx, studio::API_CURL_SUMMARY_BINARY_BODY_LABEL, &[])),
    };
    parts.extend(body);
    parts.join(" · ")
}

fn warning_kind(kind: WarningKind) -> String {
    serde_json::to_value(kind)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

pub(super) fn warning_list(
    testid: &'static str,
    row: &'static str,
    warnings: &[CurlWarning],
    cx: &App,
) -> AnyElement {
    let rows = warnings.iter().map(|w| {
        let message = t(cx, w.message, &w.params);
        mark(row, div().child(text(message)))
            .data("kind", warning_kind(w.kind))
            .role(gpui::Role::ListItem, "")
    });
    let list = div().flex().flex_col().children(rows);
    mark(testid, div().child(alert(AlertVariant::Warn).child(list))).into_any_element()
}

/// The visible lines of a curl command box: the web's `min-h-32`, then it grows.
const COMMAND_ROWS: (usize, usize) = (7, 16);

struct ImportDialog {
    frame: Frame,
    tabs: Entity<TabsStore>,
    command: Entity<TextareaState>,
    example: SharedString,
    /// The text the preview was last read from.
    previewed: String,
    preview: Debounce<Self>,
    _subscription: Subscription,
}

impl ImportDialog {
    fn new(
        frame: Frame,
        tabs: Entity<TabsStore>,
        seed: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let example = t(
            cx,
            studio::API_IMPORT_CURL_EXAMPLE,
            &[("json", "{\"id\": 1}".into())],
        );
        let command =
            cx.new(|cx| TextareaState::new(window, cx).auto_grow(COMMAND_ROWS.0, COMMAND_ROWS.1));
        let subscription = cx.subscribe(&command, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.preview.call(cx, |this, cx| {
                    this.previewed = this.command.read(cx).value().to_string();
                    cx.notify();
                });
                cx.notify();
            }
        });
        command.update(cx, |state, cx| state.set_value(seed.clone(), window, cx));
        Self {
            frame,
            tabs,
            command,
            example: example.into(),
            previewed: seed,
            preview: Debounce::new(Duration::from_millis(PREVIEW_DELAY_MS)),
            _subscription: subscription,
        }
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.command.read(cx).value().to_string();
        let Ok(parsed) = parse_curl(&text) else {
            return;
        };
        open_parsed(&self.tabs, &parsed, cx);
        self.frame.close(window, cx);
    }
}

impl Render for ImportDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let typed = self.command.read(cx).value().to_string();
        let blank = typed.trim().is_empty();
        let parsed = (!self.previewed.trim().is_empty()).then(|| parse_curl(&self.previewed));
        let failed = matches!(parsed, Some(Err(_)));
        let title = t(cx, studio::API_IMPORT_CURL_TITLE, &[]);
        let label = t(cx, common::FIELD_COMMAND_LABEL, &[]);
        let mut view = self
            .frame
            .dialog("import-curl-dialog", title, cx)
            .size(DialogSize::Lg)
            .dirty(!blank)
            .body(
                form_textarea("import-curl-textarea", &self.command)
                    .label(label)
                    .example(self.example.clone())
                    .font_data(),
            );
        match parsed {
            Some(Err(error)) => {
                view = error_alert("import-curl-error", Some(error.to_owned()))
                    .into_iter()
                    .fold(view, Dialog::body);
            }
            _ if !blank => {
                // The line stands empty until the preview catches up.
                let parsed = parsed.and_then(Result::ok);
                let line = parsed.as_ref().map(|p| summary(p, cx)).unwrap_or_default();
                view = view.body(mark("import-curl-summary", muted_sm(line)));
                if let Some(parsed) = parsed.filter(|p| !p.warnings.is_empty()) {
                    view = view.body(warning_list(
                        "import-curl-warnings",
                        "import-curl-warning",
                        &parsed.warnings,
                        cx,
                    ));
                }
            }
            _ => {}
        }
        let this = cx.weak_entity();
        let label = t(cx, common::IMPORT_LABEL, &[]);
        let import = primary_button("import-curl-submit", label, SubmitTone::Primary)
            .disabled(blank || failed)
            .on_press(move |window, cx| {
                this.update(cx, |this, cx| this.submit(window, cx)).ok();
            });
        submits(view.footer(import), Self::submit, cx)
    }
}

/// What a copy-as-curl freezes when it opens.
pub(super) struct CopySource {
    pub state: HttpState,
    pub values: kira_studio::api::template::Values,
    pub collection_id: String,
    pub environment_id: String,
}

struct CopyDialog {
    frame: Frame,
    command: Entity<TextareaState>,
    source: CopySource,
    /// Dynamic values generated at open, so a re-read never changes the command.
    generated: Vec<String>,
    /// Secret names and the variables that hold them, as found so far.
    ids: Vec<(String, String)>,
    revealed: Revealed<Self>,
    /// Variables still to reveal, one question at a time.
    queue: VecDeque<String>,
    listing: AsyncAction,
    pending: Vec<String>,
    error: Option<String>,
}

impl Reveals for CopyDialog {
    type Key = VariableKey;

    fn revealed(&mut self) -> &mut Revealed<Self> {
        &mut self.revealed
    }

    fn ask(&self, key: &VariableKey, cx: &App) -> Ask {
        key.ask(cx)
    }

    fn failed(&mut self, _: &VariableKey, message: String) {
        self.error = Some(message);
    }

    fn settled(&mut self, _: &VariableKey, window: &mut Window, cx: &mut Context<Self>) {
        self.reveal_next(window, cx);
    }
}

/// Secrets deferred by the first pass, once per name.
fn deferred(resolved: &Resolved) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for r in &resolved.refs {
        if r.kind == kira_studio::api::reference::ReferenceKind::Deferred
            && !names.contains(&r.name)
        {
            names.push(r.name.clone());
        }
    }
    names
}

impl CopyDialog {
    fn new(frame: Frame, source: CopySource, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut generated = Vec::new();
        let now = Clock::now(cx).as_second();
        let mut record = |name: &str| {
            let value = generate(name, now)?;
            generated.push(value.clone());
            Some(value)
        };
        let first = resolve_request(&source.state, &source.values, Some(&mut record));
        let pending = deferred(&first);
        let command =
            cx.new(|cx| TextareaState::new(window, cx).auto_grow(COMMAND_ROWS.0, COMMAND_ROWS.1));
        Self {
            frame,
            command,
            source,
            generated,
            ids: Vec::new(),
            revealed: Revealed::new(GRACE),
            queue: VecDeque::new(),
            listing: AsyncAction::default(),
            pending,
            error: None,
        }
    }

    /// The names still shown as `{{name}}`.
    fn masked(&self) -> Vec<&str> {
        self.pending
            .iter()
            .filter(|name| self.value_of(name).is_none())
            .map(String::as_str)
            .collect()
    }

    fn value_of(&self, name: &str) -> Option<&str> {
        let (_, id) = self.ids.iter().find(|(n, _)| n == name)?;
        self.revealed.get(&VariableKey::Variable(id.clone()))
    }

    fn resolve(&self) -> Resolved {
        let mut values = self.source.values.clone();
        for name in &self.pending {
            if let Some(value) = self.value_of(name) {
                values.secrets.remove(name);
                values.plain.insert(name.clone(), value.to_owned());
            }
        }
        let mut at = 0;
        let mut replay = |_: &str| {
            let value = self.generated.get(at).cloned();
            at += 1;
            value
        };
        resolve_request(&self.source.state, &values, Some(&mut replay))
    }

    fn command(&self) -> String {
        let resolved = self.resolve();
        let state = &self.source.state;
        to_curl(
            &state.method,
            &resolved.url,
            &resolved.headers,
            &resolved.body,
            default_content_type(state.body_mode, &state.code_language),
        )
    }

    /// Finds each masked secret's variable, then asks the backend for one after another. The
    /// environment's row wins over the collection's, as the send does.
    fn show_secrets(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.queue.clear();
        self.error = None;
        let scopes = [
            (
                VariableScope::ENVIRONMENT,
                self.source.environment_id.clone(),
            ),
            (VariableScope::COLLECTION, self.source.collection_id.clone()),
        ];
        let calls: Vec<_> = scopes
            .into_iter()
            .filter(|(_, owner)| !owner.is_empty())
            .map(|(scope, owner_id)| {
                client::call(
                    VARIABLES_SERVICE_LIST,
                    (VariablesScopeArgs { scope, owner_id },),
                    cx,
                )
            })
            .collect();
        let handle = window.window_handle();
        self.listing.run_latest(
            cx,
            |this| &mut this.listing,
            move |_| async move {
                let mut rows = Vec::new();
                for call in calls {
                    rows.extend(call.wait().await?);
                }
                Ok(rows)
            },
            move |rows, this, cx| {
                let masked: Vec<String> = this.masked().iter().map(|n| (*n).to_owned()).collect();
                for name in masked {
                    let Some(row) = rows.iter().find(|v| v.is_secret && v.name == name) else {
                        continue;
                    };
                    this.ids.retain(|(n, _)| n != &name);
                    this.ids.push((name, row.id.clone()));
                    this.queue.push_back(row.id.clone());
                }
                run_later(cx.weak_entity(), handle, cx, Self::reveal_next);
            },
        );
    }

    fn reveal_next(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.queue.pop_front() {
            reveal(self, VariableKey::Variable(id), window, cx);
        }
    }

    /// The rows are being read, or a secret's gate is still open.
    fn revealing(&self) -> bool {
        self.listing.pending()
            || !self.queue.is_empty()
            || self
                .ids
                .iter()
                .any(|(_, id)| self.revealed.is_pending(&VariableKey::Variable(id.clone())))
    }

    fn hide_secrets(&mut self) {
        self.listing.abort();
        self.queue.clear();
        self.revealed.forget_all();
    }
}

impl Render for CopyDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let command = self.command();
        if self.command.read(cx).value() != command.as_str() {
            let next = command.clone();
            self.command
                .update(cx, |state, cx| state.set_value(next, window, cx));
        }
        let masked = self.masked();
        let any_shown = masked.len() < self.pending.len();
        let title = t(cx, studio::API_COPY_AS_CURL_TITLE, &[]);
        let mut view = self
            .frame
            .dialog("copy-as-curl-dialog", title, cx)
            .size(DialogSize::Xl)
            .body(
                form_textarea("copy-as-curl-command", &self.command)
                    .label(t(cx, common::FIELD_COMMAND_LABEL, &[]))
                    .readonly(true)
                    .font_data(),
            );
        if !self.pending.is_empty() {
            let strip = if masked.is_empty() {
                t(cx, studio::API_CURL_REAL_SECRETS_BODY, &[])
            } else {
                let args = [
                    ("count", Arg::from(masked.len() as i64)),
                    ("names", Arg::from(masked.join(", ").as_str())),
                ];
                let message = if any_shown {
                    studio::API_CURL_SECRETS_STILL_HIDDEN_BODY
                } else {
                    studio::API_CURL_SECRETS_HIDDEN_BODY
                };
                t(cx, message, &args)
            };
            let variant = if any_shown {
                AlertVariant::Warn
            } else {
                AlertVariant::Info
            };
            view = view.body(mark(
                "copy-as-curl-strip",
                div().child(alert(variant).child(text(strip))),
            ));
            let mut actions = row(Space::S3);
            if any_shown {
                let this = cx.weak_entity();
                let label = t(cx, studio::API_COPY_AS_CURL_HIDE_LABEL, &[]);
                actions = actions.child(
                    action_button("copy-as-curl-hide")
                        .label(label)
                        .variant(ButtonVariant::Link)
                        .on_press(move |_, cx| {
                            this.update(cx, |this, cx| {
                                this.hide_secrets();
                                cx.notify();
                            })
                            .ok();
                        }),
                );
            }
            if !masked.is_empty() {
                let this = cx.weak_entity();
                let label = t(cx, studio::API_COPY_AS_CURL_REVEAL_LABEL, &[]);
                actions = actions.child(
                    action_button("copy-as-curl-reveal")
                        .label(label)
                        .variant(ButtonVariant::Link)
                        .pending(self.revealing())
                        .on_press(move |window, cx| {
                            this.update(cx, |this, cx| this.show_secrets(window, cx))
                                .ok();
                        }),
                );
            }
            view = view.body(actions);
        }
        if !self.generated.is_empty() {
            let note = t(cx, studio::API_CURL_DYNAMIC_VALUES_HINT, &[]);
            view = view.body(mark("copy-as-curl-dynamic-note", muted(note)));
        }
        let error = self.listing.error().map(str::to_owned);
        view = error_alert("copy-as-curl-error", error.or_else(|| self.error.clone()))
            .into_iter()
            .fold(view, Dialog::body);
        let label = t(cx, common::ACTION_COPY_LABEL, &[]);
        let copy = move |cx: &mut App| {
            cx.write_to_clipboard(ClipboardItem::new_string(command.clone()));
        };
        let pressed = copy.clone();
        let button = primary_button("copy-as-curl-copy", label, SubmitTone::Primary)
            .on_press(move |_, cx| pressed(cx));
        submits(view.footer(button), move |_, _, cx| copy(cx), cx)
    }
}

struct DynamicDialog {
    frame: Frame,
    filter: Entity<InputState>,
    /// One sample per name, made anew at each open.
    samples: Vec<(&'static str, String)>,
    _subscription: Subscription,
}

impl DynamicDialog {
    fn new(frame: Frame, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (filter, subscription) = filter_input(common::ACTION_FILTER_LABEL, window, cx);
        let now = Clock::now(cx).as_second();
        let samples = FAKE_NAMES
            .iter()
            .map(|name| (*name, generate(name, now).unwrap_or_default()))
            .collect();
        Self {
            frame,
            filter,
            samples,
            _subscription: subscription,
        }
    }
}

impl Render for DynamicDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let query = self.filter.read(cx).value().trim().to_owned();
        let copy = t(cx, common::ACTION_COPY_LABEL, &[]);
        let rows: Vec<_> = self
            .samples
            .iter()
            .filter(|(name, sample)| matches_query(name, &query) || matches_query(sample, &query))
            .map(|(name, sample)| {
                let reference = format!("{{{{{name}}}}}");
                let copied = reference.clone();
                let body = row(Space::S3)
                    .w_full()
                    .justify_between()
                    .child(mark(
                        "dynamic-values-reference",
                        data_of(text(reference.clone())).flex_none(),
                    ))
                    .child(
                        badge("dynamic-values-sample")
                            .variant(BadgeVariant::Info)
                            .truncate(true)
                            .child(text(sample.clone())),
                    );
                list_row("dynamic-values-fake-row", format!("{copy} {reference}"))
                    .focus_key(*name)
                    .inset(Space::S2)
                    .body(body)
                    .data("name", *name)
                    .on_press(move |_, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
                    })
            })
            .collect();
        let title = t(cx, studio::API_DYNAMIC_VALUES_TITLE, &[]);
        let search = search_field(
            "dynamic-values-filter",
            &self.filter,
            t(cx, common::ACTION_FILTER_LABEL, &[]),
            t(cx, common::ACTION_CLEAR_SEARCH_LABEL, &[]),
        )
        .size(InputSize::KiraLg);
        let mut view = self
            .frame
            .dialog("dynamic-values-dialog", title, cx)
            .size(DialogSize::Lg)
            .body(search);
        if rows.is_empty() {
            let note = t(cx, common::STATE_NO_MATCHES_EMPTY, &[]);
            view = view.body(mark("dynamic-values-filter-empty", div().child(text(note))));
        }
        view.body(div().flex().flex_col().gap_by(Space::S3).children(rows))
    }
}
