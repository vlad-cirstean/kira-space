//! One request tab: its state, the reads it follows and the widgets over both.

use gpui::{App, Context, Entity, Subscription, Window};
use gpui_component::input::{InputEvent, InputState};
use kira_core::behaviour::action::AsyncAction;
use kira_core::behaviour::content_type::content_type_for;
use kira_core::slices::SliceWindow;
use kira_core::text::t;
use kira_i18n::messages::catalog::studio;
use kira_query::client::{self};
use kira_studio::api::request::{BinaryFile, FormRow, HttpState};
use kira_studio::api::url;
use kira_ui::forms::{FieldRow, SuggestField};
use kira_wire::bridge::{COLLECTIONS_SERVICE_SAVE_REQUEST, CollectionsSaveRequestArgs};
use kira_wire::model::CollectionItem;
use kira_wire::model::SavedRequest;

use crate::curl::parse_curl;
use crate::environments::ShowsError;
use crate::raw_text;

use super::body::Editors;
use super::send::{Run, resolve_request, unresolved};
use super::settings::SettingsInputs;
use super::tables::Tables;
use super::title_of;
use crate::http::Draft as SaveDraft;
use crate::request::{Find, RequestView, TabCore};

pub(crate) struct HttpView {
    pub(super) core: TabCore<HttpState>,
    pub(super) url: Entity<InputState>,
    pub(super) url_field: Entity<SuggestField>,
    pub(super) tables: Tables,
    pub(super) editors: Editors,
    pub(super) settings: SettingsInputs,
    pub(super) run: Run,
    pub(super) jar: AsyncAction,
    pub(super) settings_scroll: gpui::ScrollHandle,
    /// The response area's editor and its own choices.
    pub(super) response: super::response::ResponseArea,
    pub(super) request_find: Find,
    _subscriptions: Vec<Subscription>,
}

impl ShowsError for HttpView {
    fn show_error(&mut self, error: Option<String>) {
        self.core.error = error;
    }
}

impl HttpView {
    pub(crate) fn new(
        tab_id: &str,
        win: &SliceWindow,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let core = TabCore::<HttpState>::new(tab_id, win, window, cx);
        let (url, url_field) = core.address(
            "http-url",
            (studio::HTTP_URL_LABEL, studio::HTTP_URL_EXAMPLE),
            core.state.url.clone(),
            window,
            cx,
        );
        let mut subscriptions =
            vec![
                cx.subscribe_in(&url, window, |this, url, event: &InputEvent, window, cx| {
                    this.url_event(url, event, window, cx);
                }),
            ];
        subscriptions.extend(Self::follow_subscriptions(&core, window, cx));
        let tables = Tables::new(&core.scope, window, cx);
        let editors = Editors::new(&core.state, window, cx);
        let settings = SettingsInputs::new(window, cx);
        let response = super::response::ResponseArea::new(window, cx);
        let view = Self {
            core,
            url,
            url_field,
            tables,
            editors,
            settings,
            run: Run::default(),
            jar: AsyncAction::default(),
            settings_scroll: gpui::ScrollHandle::new(),
            response,
            request_find: Find::new(window, cx),
            _subscriptions: subscriptions,
        };
        view.started(window, cx);
        view
    }

    /// The references nothing fills, shown as the header chip.
    pub(super) fn unresolved_names(&self) -> Vec<kira_studio::api::template::Reference> {
        let resolved = resolve_request(&self.core.state, &self.core.scope.borrow().values, None);
        unresolved(&resolved.refs).into_iter().cloned().collect()
    }

    pub(super) fn unresolved_hint(&self, cx: &App) -> String {
        super::send::unresolved_hint(&self.unresolved_names().iter().collect::<Vec<_>>(), cx)
    }

    /// The URL is the only stored form of the parameters: a table edit rewrites its query.
    pub(super) fn params_edited(
        &mut self,
        rows: &[FieldRow],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let before = url::parse_query(url::split(&self.core.state.url).1);
        let real: Vec<&FieldRow> = rows
            .iter()
            .filter(|r| !r.name.is_empty() || !r.value.is_empty())
            .collect();
        let pairs: Vec<url::Pair> = real
            .iter()
            .enumerate()
            .map(|(at, r)| url::Pair {
                name: r.name.clone(),
                value: r.value.clone(),
                bare: before.get(at).is_some_and(|p| p.bare && p.name == r.name),
            })
            .collect();
        let descriptions: Vec<(String, String)> = real
            .iter()
            .map(|r| (r.name.clone(), r.description.clone()))
            .collect();
        let text = url::with_query(&self.core.state.url, &pairs);
        self.set_params(text, descriptions);
        self.persist(cx);
        self.sync_widgets(window, cx);
        self.publish(cx);
        cx.notify();
    }

    pub(super) fn set_form_row(
        &mut self,
        row: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
        apply: impl FnOnce(&mut FormRow),
    ) {
        self.tables.promote_form(row, window, cx);
        let Some(rows) = self.tables.edit_form(row, apply, cx) else {
            return;
        };
        self.change(window, cx, |state| state.form_data = rows);
    }

    /// Asks for one file; only its path, name and size come back.
    pub(super) fn choose_form_file(
        &mut self,
        row: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let title = t(cx, studio::HTTP_BODY_CHOOSE_FILE_LABEL, &[]);
        self.choose_file(
            title,
            Vec::new(),
            window,
            cx,
            move |view, file, window, cx| {
                view.set_form_row(row, window, cx, |held| {
                    held.path = file.path;
                    content_type_for(&file.name).clone_into(&mut held.content_type);
                    held.file_name = file.name;
                    held.file_size = file.size;
                });
            },
        );
    }

    pub(super) fn choose_binary_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let title = t(cx, studio::HTTP_BODY_CHOOSE_FILE_LABEL, &[]);
        self.choose_file(title, Vec::new(), window, cx, |view, file, window, cx| {
            view.change(window, cx, |state| {
                state.binary_file = Some(BinaryFile {
                    path: file.path,
                    name: file.name,
                    size: file.size,
                });
            });
        });
    }

    fn url_event(
        &mut self,
        url: &Entity<InputState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            InputEvent::Change => {
                let text = url.read(cx).value().to_string();
                // A paste arrives as one change longer than a keystroke.
                if text.len() > self.core.state.url.len() + 1 && self.paste_curl(&text, window, cx)
                {
                    return;
                }
                if text != self.core.state.url {
                    self.change(window, cx, |state| state.url = text);
                }
            }
            InputEvent::PressEnter { .. } => self.send(cx),
            InputEvent::Blur | InputEvent::Focus => {}
        }
    }

    /// A pasted command replaces the request it was pasted into; `false` when it is not one.
    pub(super) fn paste_curl(
        &mut self,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !crate::curl::looks_like_curl(text) {
            return false;
        }
        let Ok(parsed) = parse_curl(text) else {
            return false;
        };
        self.change(window, cx, |state| state.load(&parsed.request));
        true
    }

    pub(super) fn set_params(&mut self, url_text: String, pairs: Vec<(String, String)>) {
        self.core.state.url = url_text;
        self.core.state.param_descriptions =
            url::param_descriptions(pairs.iter().map(|(n, d)| (n.as_str(), d.as_str())));
    }

    pub(super) fn copy_as_curl(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let collection_id = self.collection_id(cx);
        let environment_id = self.send_environment(&collection_id, cx);
        let source = super::dialogs::CopySource {
            state: self.core.state.clone(),
            values: self.core.scope.borrow().values.clone(),
            collection_id,
            environment_id,
        };
        super::dialogs::open_copy(&self.core.win_key, source, window, cx);
    }

    pub(super) fn edit_raw(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !raw_text::editable(self.core.state.body_mode) {
            return;
        }
        let source = super::edit_raw::RawSource {
            view: cx.weak_entity(),
            text: raw_text::generate(&self.core.state),
            mode: self.core.state.body_mode,
            url: self.core.state.url.clone(),
        };
        super::edit_raw::open_edit_raw(&self.core.win_key, source, window, cx);
    }
}

impl RequestView for HttpView {
    type Draft = HttpState;

    fn core(&self) -> &TabCore<HttpState> {
        &self.core
    }

    fn core_mut(&mut self) -> &mut TabCore<HttpState> {
        &mut self.core
    }

    fn used_names(&self) -> Vec<String> {
        resolve_request(&self.core.state, &self.core.scope.borrow().values, None)
            .refs
            .into_iter()
            .map(|r| r.name)
            .collect()
    }

    /// Sets every widget that differs from the state.
    fn sync_widgets(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.url.read(cx).value() != self.core.state.url.as_str() {
            let text = self.core.state.url.clone();
            self.url
                .update(cx, |url, cx| url.set_value(text, window, cx));
        }
        self.settings.sync(&self.core.state, window, cx);
        self.tables.sync(&self.core.state, window, cx);
        self.editors
            .sync(&self.core.state, &self.core.scope, window, cx);
    }

    fn scope_changed(&mut self, cx: &mut Context<Self>) {
        self.editors.scope_changed(&self.core.scope, cx);
    }

    fn filter_rows(&mut self, text: &str, cx: &mut Context<Self>) {
        self.tables.set_filter(text, cx);
    }

    fn title(&self, cx: &App) -> String {
        title_of(&self.core.state.name, &self.core.state.url, cx)
    }

    fn save_draft(&self) -> SaveDraft {
        SaveDraft::Http(Box::new(self.core.state.saved()))
    }

    fn write_call(
        &self,
        item_id: String,
        name: String,
        request: SavedRequest,
        expect: Option<SavedRequest>,
        expect_name: Option<String>,
        cx: &App,
    ) -> client::Call<CollectionItem> {
        let args = CollectionsSaveRequestArgs {
            item_id,
            name,
            request,
            expect,
            expect_name,
        };
        client::call(COLLECTIONS_SERVICE_SAVE_REQUEST, (args,), cx)
    }
}
