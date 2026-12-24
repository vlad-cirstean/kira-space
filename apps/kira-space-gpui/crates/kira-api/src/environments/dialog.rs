//! The variables file dialog: an environment's form and agent access, and any file's YAML, over
//! one draft. The draft text is the only saved state: the form sends node edits and takes the new
//! text back, so comments and key order stay.

use std::collections::HashMap;
use std::time::Duration;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, AppContext as _, Context, Empty, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, Toggled, WeakEntity, Window, div, px,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::behaviour::draft::{GuardedDraft, Source};
use kira_core::settings::SettingsStore;
use kira_core::text::t;
use kira_core::view::confirm::ask_discard;
use kira_core::view::hue::hue;
use kira_core::view::layers::{HostLayers, LayerSlot};
use kira_core::view::overlays::open_menu;
use kira_editor::{Editor, EditorEvent, EditorLanguage, EditorOptions};
use kira_i18n::messages::catalog::{common, workbench};
use kira_query::client::{self, CallError, Keep};
use kira_query::error::error_text;
use kira_query::key::Key;
use kira_query::query::Query;
use kira_studio::environments::{config_form, file_form};
use kira_ui::controls::{
    ActionButton, AlertVariant, ButtonSize, ButtonVariant, action_button, alert, save_error,
};
use kira_ui::forms::{ToggleItem, ToggleSize, form_checkbox, form_input, tags_input, toggle_group};
use kira_ui::mark::{mark, text};
use kira_ui::overlay::{DialogSize, dialog};
use kira_ui::style::KiraStyle as _;
use kira_ui::timer::Debounce;
use kira_ui::tokens::{colours, lengths};
use kira_wire::bridge;
use kira_wire::bridge::{ApiFileArgs, ApiFormArgs, ApiSaveFileArgs};
use kira_wire::configfs::FormResult;
use serde_json::{Value, json};

use super::actions;
use super::data::{follow, refresh};
use super::secrets::SecretsSection;

const DECODE_DELAY: Duration = Duration::from_millis(200);
const APPLY_DELAY: Duration = Duration::from_millis(250);

/// The offered subset of the storable colours.
const COLOURS: [&str; 12] = [
    "none", "red", "orange", "amber", "lime", "green", "teal", "sky", "blue", "violet", "magenta",
    "grey",
];

/// The window's holder of the dialog; its view is a window host.
pub(crate) struct DialogHost {
    open: Option<(Entity<FileDialog>, Subscription)>,
    slot: LayerSlot,
    layers: HostLayers,
}

impl DialogHost {
    pub(crate) fn new(window: &Window, cx: &mut Context<Self>) -> Self {
        Self {
            open: None,
            slot: LayerSlot::default(),
            layers: HostLayers::of(window, cx),
        }
    }

    /// Opens `file` on `section`: `environment`, `agent` or `yaml`.
    pub(crate) fn open(
        &mut self,
        file: String,
        section: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let host = cx.entity().downgrade();
        let view = cx.new(|cx| FileDialog::new(file, section, host, window, cx));
        let subscription = cx.observe(&view, |_, _, cx| cx.notify());
        self.open = Some((view, subscription));
        self.layers.sync(&mut self.slot, true, window, cx);
        cx.notify();
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open = None;
        self.layers.sync(&mut self.slot, false, window, cx);
        cx.notify();
    }
}

impl Render for DialogHost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some((view, _)) = &self.open else {
            return Empty.into_any_element();
        };
        let top = self.layers.is_top(&self.slot, cx);
        view.update(cx, |view, _| view.top = top);
        view.clone().into_any_element()
    }
}

/// Puts an answer in the file read's cache, so that the form never follows an older text.
fn cache_file(detail: &bridge::ApiFileDetail, cx: &App) {
    let args = ApiFileArgs {
        file: detail.file.clone(),
    };
    if let Ok(key) = Key::new(bridge::API_CONFIG_SERVICE_FILE, &(args,)) {
        client::set(&key, detail.clone(), cx);
    }
}

struct FileDialog {
    file: String,
    /// The section asked for; only a readable environment file has the first two.
    wanted: String,
    host: WeakEntity<DialogHost>,
    stored: Option<Query<bridge::ApiFileDetail>>,
    draft: GuardedDraft<String>,
    /// The file's model and the one the draft text decodes to; edits are their difference.
    model: Value,
    baseline: Value,
    problem: Option<kira_wire::configfs::Problem>,
    undecodable: bool,
    /// The text the model was last read from.
    decoded: Option<String>,
    applying: bool,
    apply_again: bool,
    save_after: bool,
    editor: Entity<Editor>,
    name: Entity<InputState>,
    description: Entity<InputState>,
    /// What each form input last showed or sent. A draw can run before the typed change is heard,
    /// so an input is only rewritten when the model moved away from this.
    shown: HashMap<String, String>,
    hosts: HashMap<String, (Entity<InputState>, Subscription)>,
    decode: Debounce<Self>,
    apply: Debounce<Self>,
    secrets: Entity<SecretsSection>,
    error: Option<String>,
    top: bool,
    _subscriptions: Vec<Subscription>,
}

fn show_yaml_button(testid: &'static str, view: Entity<FileDialog>, cx: &App) -> ActionButton {
    action_button(testid)
        .label(t(cx, common::CONFIG_FORM_SHOW_YAML_LABEL, &[]))
        .variant(ButtonVariant::Link)
        .on_press(move |_, cx| {
            view.update(cx, |this, cx| this.show_section("yaml", cx));
        })
}

fn text_of(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

impl FileDialog {
    fn new(
        file: String,
        wanted: String,
        host: WeakEntity<DialogHost>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let options = EditorOptions {
            language: EditorLanguage::Yaml,
            label: t(cx, workbench::ENVIRONMENTS_FILE_EDITOR_FILE_ARIA, &[]).into(),
            ..EditorOptions::default()
        };
        let editor = Editor::new(options, "", window, cx);
        let name = cx.new(|cx| InputState::new(window, cx));
        let description = cx.new(|cx| InputState::new(window, cx));
        let args = ApiFileArgs { file: file.clone() };
        let stored = Key::new(bridge::API_CONFIG_SERVICE_FILE, &(args,))
            .ok()
            .map(|key| Query::new(&key, Keep::WhileOpen, cx));
        let mut subscriptions: Vec<Subscription> = follow(cx).into();
        subscriptions.extend(stored.as_ref().map(|q| q.observe(cx)));
        subscriptions.push(cx.observe_in(&cx.entity(), window, |this, _, window, cx| {
            this.load(window, cx);
        }));
        subscriptions.push(cx.subscribe(&editor, |this, editor, event, cx| {
            if *event == EditorEvent::Changed {
                let text = editor.read(cx).text(cx).to_string();
                this.draft.edit(text);
                this.decode.call(cx, Self::read_draft);
                cx.notify();
            }
        }));
        subscriptions.push(cx.subscribe(&name, |this, input, event, cx| {
            if matches!(event, InputEvent::Change) {
                let value = input.read(cx).value().to_string();
                this.set_model("name", json!(value), cx);
            }
        }));
        subscriptions.push(cx.subscribe(&description, |this, input, event, cx| {
            if matches!(event, InputEvent::Change) {
                let value = input.read(cx).value().to_string();
                this.set_model("description", json!(value), cx);
            }
        }));
        // A cached answer sends no notify, so it is read here.
        cx.defer_in(window, |this, window, cx| this.load(window, cx));
        Self {
            file,
            wanted,
            host,
            stored,
            draft: GuardedDraft::new(String::new()),
            model: Value::Null,
            baseline: Value::Null,
            problem: None,
            undecodable: false,
            decoded: None,
            applying: false,
            apply_again: false,
            save_after: false,
            editor,
            name,
            description,
            shown: HashMap::new(),
            hosts: HashMap::new(),
            decode: Debounce::new(DECODE_DELAY),
            apply: Debounce::new(APPLY_DELAY),
            secrets: cx.new(|cx| SecretsSection::new(window, cx)),
            error: None,
            top: true,
            _subscriptions: subscriptions,
        }
    }

    fn detail<'a>(&'a self, cx: &'a App) -> Option<&'a bridge::ApiFileDetail> {
        self.stored.as_ref().and_then(|q| q.state(cx).data)
    }

    fn is_environment(&self, cx: &App) -> bool {
        self.detail(cx).is_some_and(|d| d.kind == "environment")
    }

    fn section(&self, cx: &App) -> String {
        if self.is_environment(cx) {
            self.wanted.clone()
        } else {
            "yaml".to_owned()
        }
    }

    /// Takes a read file in while the draft is untouched.
    fn load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(detail) = self.detail(cx) else {
            return;
        };
        let source = Source {
            value: detail.text.clone(),
            hash: detail.hash.clone(),
        };
        self.draft.follow(Some(&source));
        self.show_draft(window, cx);
        if self.decoded.as_deref() != Some(self.draft.draft().as_str()) && !self.draft.dirty() {
            self.read_draft(cx);
        }
    }

    fn show_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.draft.draft().clone();
        self.editor
            .update(cx, |editor, cx| editor.set_text(text, window, cx));
    }

    /// Decodes the draft into the form's model.
    fn read_draft(&mut self, cx: &mut Context<Self>) {
        // Only an environment file has a form.
        if !self.is_environment(cx) {
            return;
        }
        let text = self.draft.draft().clone();
        self.decoded = Some(text.clone());
        self.ask_form(text.clone(), Vec::new(), cx, move |this, result, cx| {
            if *this.draft.draft() != text {
                return;
            }
            match result {
                Ok(result) => {
                    this.undecodable = result.problem.is_some();
                    this.problem = result.problem;
                    if !result.value.is_null() {
                        this.baseline = result.value.clone();
                        this.model = result.value;
                    }
                }
                Err(error) => {
                    this.undecodable = true;
                    this.problem = Some(problem_of(error_text(&error)));
                }
            }
            cx.notify();
        });
    }

    fn ask_form(
        &self,
        text: String,
        edits: Vec<kira_wire::configfs::Edit>,
        cx: &mut Context<Self>,
        done: impl FnOnce(&mut Self, Result<FormResult, CallError>, &mut Context<Self>) + 'static,
    ) {
        let args = ApiFormArgs {
            file: self.file.clone(),
            text,
            edits,
        };
        let call = client::call(bridge::API_CONFIG_SERVICE_FORM, (args,), cx);
        cx.spawn(async move |this, cx| {
            let result = call.wait().await;
            this.update(cx, |this, cx| done(this, result, cx)).ok();
        })
        .detach();
    }

    fn set_model(&mut self, key: &str, value: Value, cx: &mut Context<Self>) {
        self.shown.insert(key.to_owned(), text_of(&value));
        let Some(map) = self.model.as_object_mut() else {
            return;
        };
        let empty = value.is_null() || value.as_str() == Some("");
        if map.get(key) == Some(&value) || (empty && map.get(key).is_none()) {
            return;
        }
        if value.is_null() {
            map.remove(key);
        } else {
            map.insert(key.to_owned(), value);
        }
        // Typing sends one call once it pauses, not one per key.
        self.apply.call(cx, Self::apply_model);
        cx.notify();
    }

    fn variables(&self) -> Vec<Value> {
        self.model["variables"]
            .as_array()
            .cloned()
            .unwrap_or_default()
    }

    fn set_variable(&mut self, index: usize, next: &Value, cx: &mut Context<Self>) {
        let mut rows = self.variables();
        if let Some(row) = rows.get_mut(index) {
            *row = file_form::clean_variable(next);
            self.set_model("variables", Value::Array(rows), cx);
        }
    }

    /// Sends the model's edits to the draft text, one call at a time.
    fn apply_model(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        if self.applying {
            self.apply_again = true;
            return;
        }
        let edits = file_form::diff(&self.baseline, &self.model);
        if edits.is_empty() {
            self.finish_apply(cx);
            return;
        }
        self.applying = true;
        let sent = self.model.clone();
        let text = self.draft.draft().clone();
        self.ask_form(text, edits, cx, move |this, result, cx| {
            this.applying = false;
            match result {
                Ok(result) => {
                    this.decoded = Some(result.text.clone());
                    this.draft.edit(result.text);
                    this.problem = result.problem;
                    this.baseline = if result.value.is_null() {
                        sent
                    } else {
                        result.value
                    };
                }
                Err(error) => {
                    this.problem = Some(problem_of(error_text(&error)));
                    // Text typed during the failed call still has to be sent.
                    if std::mem::take(&mut this.apply_again) {
                        this.apply_model(cx);
                    } else {
                        this.save_after = false;
                    }
                    cx.notify();
                    return;
                }
            }
            if std::mem::take(&mut this.apply_again) {
                this.apply_model(cx);
            } else {
                this.finish_apply(cx);
            }
            cx.notify();
        });
    }

    fn finish_apply(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.save_after) && self.problem.is_none() {
            self.write(cx);
        }
    }

    fn can_save(&self, cx: &App) -> bool {
        !self.draft.saving()
            && self.draft.dirty()
            && !(self.section(cx) != "yaml" && self.problem.is_some())
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        if !self.can_save(cx) {
            return;
        }
        if self.section(cx) == "yaml" {
            self.write(cx);
        } else {
            // The form's last edit lands first.
            self.apply.cancel();
            self.save_after = true;
            self.apply_model(cx);
        }
    }

    fn write(&mut self, cx: &mut Context<Self>) {
        let file = self.file.clone();
        let app = cx.to_async();
        self.draft.save(
            cx,
            |this| &mut this.draft,
            move |text, base_hash| async move {
                let args = ApiSaveFileArgs {
                    file,
                    text,
                    base_hash,
                };
                let call = app
                    .update(|cx| client::call(bridge::API_CONFIG_SERVICE_SAVE_FILE, (args,), cx));
                let saved = call.wait().await?;
                app.update(|cx| cache_file(&saved, cx));
                Ok(saved.hash)
            },
            |_, cx| refresh(cx),
        );
        cx.notify();
    }

    /// Reads the file afresh, then drops the edits (`keep` false) or writes them over it.
    fn refetch(&mut self, keep: bool, window: &mut Window, cx: &mut Context<Self>) {
        let args = ApiFileArgs {
            file: self.file.clone(),
        };
        let call = client::call(bridge::API_CONFIG_SERVICE_FILE, (args,), cx);
        cx.spawn_in(window, async move |this, cx| {
            let result = call.wait().await;
            this.update_in(cx, |this, window, cx| {
                match result {
                    Ok(fresh) => {
                        cache_file(&fresh, cx);
                        let source = Source {
                            value: fresh.text,
                            hash: fresh.hash,
                        };
                        if keep {
                            this.draft.overwrite(&source);
                            this.draft.clear_error();
                            this.write(cx);
                        } else {
                            this.draft.reset_to(Some(&source));
                            this.show_draft(window, cx);
                            this.read_draft(cx);
                        }
                        refresh(cx);
                    }
                    Err(error) => this.error = Some(error_text(&error)),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let source = self.detail(cx).map(|d| Source {
            value: d.text.clone(),
            hash: d.hash.clone(),
        });
        self.draft.reset_to(source.as_ref());
        self.show_draft(window, cx);
        self.read_draft(cx);
        cx.notify();
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.host.update(cx, |host, cx| host.close(window, cx)).ok();
    }

    fn show_section(&mut self, section: &str, cx: &mut Context<Self>) {
        self.wanted = section.to_owned();
        if section != "yaml" {
            self.read_draft(cx);
        }
        cx.notify();
    }

    fn tabs(&self, section: &str, cx: &mut Context<Self>) -> AnyElement {
        let environment = self.is_environment(cx);
        let tabs = [
            ("environment", common::FIELD_ENVIRONMENT_LABEL),
            ("agent", common::MCP_ACCESS_LABEL),
            ("yaml", common::YAML_LABEL),
        ];
        let mut row = div().flex().gap(px(lengths::S_2)).border_b_1().edge();
        for (id, label) in tabs
            .into_iter()
            .filter(|(id, _)| environment || *id == "yaml")
        {
            let on = id == section;
            let label: SharedString = t(cx, label, &[]).into();
            let errors = self.errors_of(id);
            let mut tab = div()
                .id(SharedString::from(format!("api-tab-{id}")))
                .role(Role::Button)
                .aria_label(label.clone())
                .aria_toggled(if on { Toggled::True } else { Toggled::False })
                .flex()
                .items_center()
                .gap(px(lengths::S_1))
                .px(px(lengths::S_3))
                .h(px(lengths::H_MD))
                .border_b_2()
                .when(on, |tab| tab.border_color(colours::ACCENT.hsla()))
                .on_click(cx.listener(move |this, _, _, cx| this.show_section(id, cx)))
                .child(text(label));
            if errors > 0 {
                tab = tab.child(mark(
                    format!("api-tab-{id}-errors"),
                    div()
                        .px(px(lengths::S_1))
                        .text_color(colours::ERROR.hsla())
                        .child(text(errors.to_string())),
                ));
            }
            row = row.child(mark(format!("api-tab-{id}"), tab));
        }
        row.into_any_element()
    }

    fn claims(&self, section: &str) -> &'static [&'static str] {
        match section {
            "environment" => &["/name", "/description", "/color"],
            "agent" => &["/agentAutoApproveReads", "/agentReview"],
            _ => &[],
        }
    }

    fn errors_of(&self, section: &str) -> usize {
        usize::from(
            self.claims(section)
                .iter()
                .any(|p| self.error_for(p).is_some()),
        )
    }

    fn error_for(&self, pointer: &str) -> Option<&str> {
        let problem = self.problem.as_ref()?;
        config_form::covers(&problem.path, pointer).then_some(problem.message.as_str())
    }

    /// The form's problem that no field claims.
    fn unclaimed(&self) -> Option<&kira_wire::configfs::Problem> {
        let problem = self.problem.as_ref()?;
        let claimed = ["environment", "agent"]
            .iter()
            .flat_map(|s| self.claims(s))
            .any(|p| config_form::covers(&problem.path, p));
        (!claimed).then_some(problem)
    }

    fn field(&self, label: String, control: impl IntoElement, pointer: Option<&str>) -> gpui::Div {
        let mut field = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(px(lengths::S_1))
            .child(text(label))
            .child(control);
        if let Some(error) = pointer.and_then(|p| self.error_for(p)) {
            field = field.child(
                div()
                    .text_color(colours::ERROR.hsla())
                    .child(text(error.to_owned())),
            );
        }
        field
    }

    fn environment_form(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        for (input, key) in [
            (self.name.clone(), "name"),
            (self.description.clone(), "description"),
        ] {
            let value = text_of(&self.model[key]);
            if self.shown.get(key) != Some(&value) {
                self.shown.insert(key.to_owned(), value.clone());
                input.update(cx, |input, cx| input.set_value(value, window, cx));
            }
        }
        let colour = match self.model["color"].as_str() {
            Some(c) if !c.is_empty() => c.to_owned(),
            _ => "none".to_owned(),
        };
        let colour_label = t(cx, common::FIELD_COLOUR_LABEL, &[]);
        let view = cx.entity();
        let current = colour.clone();
        let picker = action_button("api-environment-color-picker")
            .label(colour_label.clone())
            .variant(ButtonVariant::Dialog)
            .size(ButtonSize::KiraLg)
            .data("value", colour.clone())
            .content(
                div()
                    .size(px(14.0))
                    .rounded_full()
                    .border_1()
                    .edge()
                    .when_some(hue(&colour), |dot, c| dot.bg(c.hsla())),
            )
            .on_press(move |window, cx| {
                let rows = COLOURS
                    .iter()
                    .map(|c| {
                        let weak = view.downgrade();
                        super::table::radio(
                            "api-environment-color",
                            c,
                            c,
                            Some((*c).to_owned()),
                            &weak,
                            |this: &mut Self, color, cx| {
                                this.set_model("color", json!(color), cx);
                            },
                        )
                    })
                    .collect();
                let at = window.mouse_position();
                let items =
                    super::table::radios("api-environment-color", Some(current.clone()), rows);
                open_menu(window, at, items, cx);
            });
        let name_label = t(cx, common::FIELD_NAME_LABEL, &[]);
        let description_label = t(cx, common::FIELD_DESCRIPTION_LABEL, &[]);
        let row = div()
            .flex()
            .items_start()
            .gap(px(lengths::S_3))
            .child(self.field(
                name_label.clone(),
                form_input("api-environment-name", &self.name).label(name_label),
                Some("/name"),
            ))
            .child(
                self.field(
                    description_label.clone(),
                    form_input("api-environment-description", &self.description)
                        .label(description_label),
                    Some("/description"),
                ),
            )
            .child(self.field(colour_label, picker, Some("/color")).flex_none());
        mark("api-section-environment", row).into_any_element()
    }

    fn review(&self, class: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let app_on = SettingsStore::get(cx)
            .db_mcp
            .exec_review
            .get("curl")
            .is_some_and(|c| if class == "read" { c.read } else { c.write });
        let inherit = if app_on {
            common::MCP_REVIEW_INHERIT_ON_OPTION
        } else {
            common::MCP_REVIEW_INHERIT_OFF_OPTION
        };
        let items = [
            ("inherit", inherit),
            ("review", common::MCP_REVIEW_ALWAYS_OPTION),
            ("send", common::MCP_REVIEW_NEVER_OPTION),
        ]
        .into_iter()
        .map(|(value, label)| ToggleItem {
            value: value.into(),
            label: t(cx, label, &[]).into(),
            icon: None,
        })
        .collect();
        let chosen = self.model["agentReview"][class]
            .as_str()
            .filter(|v| !v.is_empty())
            .unwrap_or("inherit")
            .to_owned();
        let view = cx.entity();
        let group = toggle_group(
            format!("api-agent-review-{class}"),
            items,
            vec![chosen.into()],
        )
        .size(ToggleSize::Default)
        .on_change(move |values, _, cx| {
            if let Some(value) = values.first() {
                let value = value.to_string();
                view.update(cx, |this, cx| this.set_review(class, &value, cx));
            }
        });
        let label = if class == "read" {
            workbench::ENVIRONMENTS_AGENT_ACCESS_REVIEW_READ_LABEL
        } else {
            workbench::ENVIRONMENTS_AGENT_ACCESS_REVIEW_WRITE_LABEL
        };
        self.field(t(cx, label, &[]), group, None)
            .into_any_element()
    }

    fn set_review(&mut self, class: &str, value: &str, cx: &mut Context<Self>) {
        let mut next = serde_json::Map::new();
        for c in ["read", "write"] {
            let chosen = if c == class {
                value.to_owned()
            } else {
                text_of(&self.model["agentReview"][c])
            };
            if !chosen.is_empty() && chosen != "inherit" {
                next.insert(c.to_owned(), json!(chosen));
            }
        }
        let next = if next.is_empty() {
            Value::Null
        } else {
            Value::Object(next)
        };
        self.set_model("agentReview", next, cx);
    }

    fn toggle_agent(&mut self, index: usize, on: bool, cx: &mut Context<Self>) {
        let rows = self.variables();
        let Some(mut row) = rows.get(index).cloned() else {
            return;
        };
        row["agent"] = json!(on);
        if on && row["secret"].as_str().is_some_and(|s| !s.is_empty()) {
            let empty = row["agentHosts"].as_array().is_none_or(Vec::is_empty);
            if empty {
                let hosts = actions::default_agent_hosts(rows.iter().map(|v| {
                    (
                        v["name"].as_str().unwrap_or_default(),
                        v["value"].as_str().unwrap_or_default(),
                    )
                }));
                row["agentHosts"] = json!(hosts);
            }
        }
        self.set_variable(index, &row, cx);
    }

    fn set_hosts(&mut self, index: usize, hosts: Vec<String>, cx: &mut Context<Self>) {
        let Some(mut row) = self.variables().get(index).cloned() else {
            return;
        };
        row["agentHosts"] = json!(hosts);
        self.set_variable(index, &row, cx);
    }

    fn hosts_of(&self, name: &str) -> Option<(usize, Vec<String>)> {
        let index = self
            .variables()
            .iter()
            .position(|v| v["name"].as_str() == Some(name))?;
        let hosts = self.model["variables"][index]["agentHosts"]
            .as_array()
            .map(|a| a.iter().map(text_of).collect())
            .unwrap_or_default();
        Some((index, hosts))
    }

    fn add_host(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some((input, _)) = self.hosts.get(name) else {
            return;
        };
        let input = input.clone();
        let typed = input.read(cx).value().trim().to_owned();
        let Some((index, mut hosts)) = self.hosts_of(name) else {
            return;
        };
        if typed.is_empty() || hosts.contains(&typed) {
            return;
        }
        hosts.push(typed);
        input.update(cx, |input, cx| input.set_value("", window, cx));
        self.set_hosts(index, hosts, cx);
    }

    fn host_input(
        &mut self,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<InputState> {
        if let Some((input, _)) = self.hosts.get(name) {
            return input.clone();
        }
        let placeholder = t(
            cx,
            workbench::ENVIRONMENTS_AGENT_ACCESS_HOSTS_PLACEHOLDER,
            &[],
        );
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let added = name.to_owned();
        let subscription = cx.subscribe_in(&input, window, move |this, _, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                this.add_host(&added, window, cx);
            }
        });
        self.hosts
            .insert(name.to_owned(), (input.clone(), subscription));
        input
    }

    fn agent_row(
        &mut self,
        index: usize,
        row: &Value,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = text_of(&row["name"]);
        let secret = row["secret"].as_str().is_some_and(|s| !s.is_empty());
        let agent = row["agent"].as_bool().unwrap_or(false);
        let available = t(
            cx,
            workbench::ENVIRONMENTS_AGENT_ACCESS_AVAILABLE_ARIA,
            &[("name", name.clone().into())],
        );
        let view = cx.entity();
        let mut head = div()
            .flex()
            .items_center()
            .gap(px(lengths::S_2))
            .child(
                form_checkbox(format!("api-agent-available-{name}"), available)
                    .bare()
                    .checked(agent)
                    .on_change(move |on, _, cx| {
                        view.update(cx, |this, cx| this.toggle_agent(index, on, cx));
                    }),
            )
            .child(div().min_w_0().child(text(name.clone())));
        if secret {
            head = head.child(
                div()
                    .px(px(lengths::S_2))
                    .text_color(colours::FG_SUBTLE.hsla())
                    .child(text(t(cx, common::SECRET_LABEL, &[]))),
            );
        }
        let mut block = div().flex().flex_col().gap(px(lengths::S_1)).child(head);
        if secret && agent {
            let hosts: Vec<String> = row["agentHosts"]
                .as_array()
                .map(|a| a.iter().map(text_of).collect())
                .unwrap_or_default();
            let error = if hosts.is_empty() {
                Some(t(
                    cx,
                    workbench::ENVIRONMENTS_AGENT_ACCESS_HOSTS_REQUIRED_ERROR,
                    &[],
                ))
            } else {
                self.error_for(&format!("/variables/{index}/agentHosts"))
                    .or_else(|| self.error_for(&format!("/variables/{index}/agent")))
                    .map(str::to_owned)
            };
            let input = self.host_input(&name, window, cx);
            let aria = t(
                cx,
                workbench::ENVIRONMENTS_AGENT_ACCESS_HOSTS_ARIA,
                &[("name", name.clone().into())],
            );
            let view = cx.entity();
            let row_name = name.clone();
            let tags = tags_input(
                format!("api-agent-hosts-{name}"),
                hosts,
                form_input(format!("api-agent-hosts-input-{name}"), &input).label(aria),
                t(cx, common::ACTION_DELETE_LABEL, &[]),
            )
            .invalid(error.is_some())
            .on_remove(move |at, _, cx| {
                let row_name = row_name.clone();
                view.update(cx, |this, cx| {
                    if let Some((index, mut hosts)) = this.hosts_of(&row_name)
                        && at < hosts.len()
                    {
                        hosts.remove(at);
                        this.set_hosts(index, hosts, cx);
                    }
                });
            });
            block = block.child(div().pl(px(32.0)).flex().flex_col().child(tags).children(
                error.map(|error| {
                    mark(
                        format!("api-agent-hosts-error-{name}"),
                        div().text_color(colours::ERROR.hsla()).child(text(error)),
                    )
                }),
            ));
            block = block.child(
                div()
                    .pl(px(32.0))
                    .text_color(colours::FG_SUBTLE.hsla())
                    .child(text(t(
                        cx,
                        workbench::ENVIRONMENTS_AGENT_ACCESS_HOSTS_HINT,
                        &[],
                    ))),
            );
        }
        mark(format!("api-agent-row-{name}"), block).into_any_element()
    }

    fn agent_form(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let say = |cx: &App, m| t(cx, m, &[]);
        let view = cx.entity();
        let reads = form_checkbox(
            "api-agent-auto-reads",
            say(
                cx,
                workbench::ENVIRONMENTS_AGENT_ACCESS_AUTO_APPROVE_READS_LABEL,
            ),
        )
        .checked(
            self.model["agentAutoApproveReads"]
                .as_bool()
                .unwrap_or(false),
        )
        .on_change(move |on, _, cx| {
            view.update(cx, |this, cx| {
                this.set_model("agentAutoApproveReads", json!(on), cx);
            });
        });
        let review = div()
            .flex()
            .flex_col()
            .gap(px(lengths::S_2))
            .child(text(say(
                cx,
                workbench::ENVIRONMENTS_AGENT_ACCESS_REVIEW_LEGEND_LABEL,
            )))
            .child(div().text_color(colours::FG_SUBTLE.hsla()).child(text(say(
                cx,
                workbench::ENVIRONMENTS_AGENT_ACCESS_REVIEW_INTRO_BODY,
            ))))
            .child(self.review("read", cx))
            .child(self.review("write", cx));
        let rows = self.variables();
        let mut list = div().flex().flex_col().gap(px(lengths::S_2));
        for (index, row) in rows.iter().enumerate() {
            list = list.child(self.agent_row(index, row, window, cx));
        }
        let mut body = div()
            .flex()
            .flex_col()
            .gap(px(lengths::S_3))
            .child(div().text_color(colours::FG_SUBTLE.hsla()).child(text(say(
                cx,
                workbench::ENVIRONMENTS_AGENT_ACCESS_INTRO_BODY,
            ))))
            .child(reads)
            .children(self.error_for("/agentAutoApproveReads").map(|e| {
                div()
                    .text_color(colours::ERROR.hsla())
                    .child(text(e.to_owned()))
            }))
            .child(mark("api-agent-review", review))
            .children(self.error_for("/agentReview").map(|e| {
                div()
                    .text_color(colours::ERROR.hsla())
                    .child(text(e.to_owned()))
            }))
            .child(mark("api-agent-variables", list));
        if rows.is_empty() {
            body = body.child(mark(
                "api-agent-empty",
                text(say(cx, workbench::ENVIRONMENTS_CONFIG_VARIABLES_EMPTY)),
            ));
        }
        mark("api-section-agent", body).into_any_element()
    }

    fn unreadable(&self, show_yaml: bool, cx: &mut Context<Self>) -> AnyElement {
        let mut bar = alert(AlertVariant::Error).child(text(t(
            cx,
            common::CONFIG_FORM_UNREADABLE_STATUS,
            &[],
        )));
        if show_yaml {
            let view = cx.entity();
            bar = bar.child(show_yaml_button("config-file-problem-show-yaml", view, cx));
        }
        mark("config-file-problem", bar).into_any_element()
    }

    fn body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out: Vec<AnyElement> = Vec::new();
        let Some(detail) = self.detail(cx) else {
            let failed = self
                .stored
                .as_ref()
                .and_then(|q| q.state(cx).error)
                .map(error_text);
            if let Some(failed) = failed {
                out.push(
                    mark(
                        "api-variables-error",
                        alert(AlertVariant::Error).child(text(failed)),
                    )
                    .into_any_element(),
                );
            }
            return out;
        };
        let (file_problem, last_good, editable) =
            (detail.problem.clone(), detail.last_good, detail.editable);
        if last_good {
            out.push(
                mark(
                    "api-variables-last-good",
                    div().text_color(colours::FG_SUBTLE.hsla()).child(text(t(
                        cx,
                        workbench::ENVIRONMENTS_CONFIG_LAST_GOOD_HINT,
                        &[],
                    ))),
                )
                .into_any_element(),
            );
        }
        let section = self.section(cx);
        if !editable {
            if file_problem.is_some() {
                out.push(self.unreadable(false, cx));
            }
            out.push(
                mark(
                    "api-variables-read-only",
                    text(t(cx, common::CONTENT_READ_ONLY_HINT, &[])),
                )
                .into_any_element(),
            );
        } else if section != "yaml" {
            let unclaimed = self.unclaimed().cloned();
            if let Some(p) = &file_problem
                && unclaimed
                    .as_ref()
                    .is_none_or(|u| u.line != p.line || u.message != p.message)
            {
                out.push(self.unreadable(true, cx));
            }
            if let Some(u) = unclaimed {
                let view = cx.entity();
                let message = t(
                    cx,
                    common::CONFIG_FORM_PROBLEM_STATUS,
                    &[
                        ("line", u.line.into()),
                        ("message", u.message.clone().into()),
                    ],
                );
                out.push(
                    mark(
                        "api-variables-problem",
                        alert(AlertVariant::Error)
                            .child(text(message))
                            .child(show_yaml_button(
                                "api-variables-problem-show-yaml",
                                view,
                                cx,
                            )),
                    )
                    .into_any_element(),
                );
            }
            // A text that does not decode gives the form nothing to edit.
            if self.model.is_object() && !self.undecodable {
                out.push(if section == "agent" {
                    self.agent_form(window, cx)
                } else {
                    self.environment_form(window, cx)
                });
            }
        } else {
            if file_problem.is_some() {
                out.push(self.unreadable(false, cx));
            }
            out.push(
                mark(
                    "api-variables-text",
                    div().h(px(288.0)).child(self.editor.clone()),
                )
                .into_any_element(),
            );
            out.push(self.secrets.clone().into_any_element());
        }
        if let Some(message) = self
            .draft
            .save_error()
            .map(str::to_owned)
            .or_else(|| self.error.clone())
        {
            let mut bar = save_error("api-variables", message);
            if self.draft.conflict() {
                let (reload, over) = (cx.entity(), cx.entity());
                bar = bar.conflict(
                    t(cx, common::ACTION_REFRESH_LABEL, &[]),
                    move |window, cx| {
                        reload.update(cx, |this, cx| this.refetch(false, window, cx));
                    },
                    t(cx, common::ACTION_OVERWRITE_LABEL, &[]),
                    move |window, cx| {
                        over.update(cx, |this, cx| this.refetch(true, window, cx));
                    },
                );
            }
            out.push(bar.into_any_element());
        }
        out
    }
}

fn problem_of(message: String) -> kira_wire::configfs::Problem {
    kira_wire::configfs::Problem {
        message,
        ..Default::default()
    }
}

impl Render for FileDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let name = text_of(&self.model["name"]);
        let name = if name.is_empty() {
            kira_studio::environments::environment_name(
                self.detail(cx).map_or("", |d| d.file.as_str()),
            )
        } else {
            name
        };
        let title = t(
            cx,
            workbench::ENVIRONMENTS_FILE_EDITOR_TITLE,
            &[("name", name.into())],
        );
        let section = self.section(cx);
        let editable = self.detail(cx).is_some_and(|d| d.editable);
        let tabs = (self.detail(cx).is_some() && editable).then(|| self.tabs(&section, cx));
        let body = self.body(window, cx);
        let view = cx.entity().downgrade();
        let (discard_close, discard, save) = (view.clone(), view.clone(), view.clone());
        let mut surface = dialog(
            "api-variables-dialog",
            title,
            t(cx, common::ACTION_CLOSE_LABEL, &[]),
        )
        .close_testid("api-variables-close")
        .size(DialogSize::Xxl)
        .fixed_height(true)
        .dirty(self.draft.dirty())
        .top(self.top)
        .keep_on_outside_click()
        .on_close(move |window, cx| {
            view.update(cx, |view, cx| view.close(window, cx)).ok();
        })
        .on_discard(move |window, cx| {
            let view = discard_close.clone();
            let handle = window.window_handle();
            ask_discard(window, cx, move |cx| {
                handle
                    .update(cx, |_, window, cx| {
                        view.update(cx, |view, cx| view.close(window, cx)).ok();
                    })
                    .ok();
            });
        })
        .children_body(tabs, body);
        surface = surface
            .footer(
                action_button("api-variables-discard")
                    .label(t(cx, common::ACTION_DISCARD_LABEL, &[]))
                    .variant(ButtonVariant::Dialog)
                    .size(ButtonSize::KiraLg)
                    .disabled(!self.draft.dirty())
                    .on_press(move |window, cx| {
                        discard.update(cx, |view, cx| view.discard(window, cx)).ok();
                    }),
            )
            .footer(
                action_button("api-variables-save")
                    .label(t(cx, common::ACTION_SAVE_LABEL, &[]))
                    .variant(ButtonVariant::DialogPrimary)
                    .size(ButtonSize::KiraLg)
                    .disabled(!self.can_save(cx))
                    .on_press(move |_, cx| {
                        save.update(cx, |view, cx| view.save(cx)).ok();
                    }),
            );
        surface
    }
}

trait Body {
    fn children_body(self, tabs: Option<AnyElement>, body: Vec<AnyElement>) -> Self;
}

impl Body for kira_ui::overlay::Dialog {
    fn children_body(mut self, tabs: Option<AnyElement>, body: Vec<AnyElement>) -> Self {
        for child in tabs.into_iter().chain(body) {
            self = self.body(child);
        }
        self
    }
}
