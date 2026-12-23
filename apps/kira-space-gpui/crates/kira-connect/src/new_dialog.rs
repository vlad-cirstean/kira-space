//! New connection: pick an engine, name it; the file is written with engine defaults. Everything
//! else is edited in the file, which opens next.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Role, StatefulInteractiveElement as _, Styled as _, Subscription,
    Toggled, Window, div, px,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::behaviour::action::AsyncAction;
use kira_core::text::t;
use kira_i18n::messages::catalog::{common, studio};
use kira_query::client;
use kira_studio::Connections;
use kira_ui::controls::{AlertVariant, ButtonSize, ButtonVariant, action_button, alert};
use kira_ui::forms::{field, form_input, search_field};
use kira_ui::icon::icon;
use kira_ui::mark::{mark, text};
use kira_ui::overlay::{DialogSize, dialog};
use kira_ui::tokens::{colours, lengths};
use kira_wire::bridge::{
    CONNECTIONS_SERVICE_CREATE, FILES_SERVICE_CHOOSE_OPEN, FileFilter, FilesChooseOpenArgs,
};
use kira_wire::connections::Input;
use kira_wire::model::McpReview;

use crate::dialogs::Dialogs;
use crate::engines::{ENGINES, by_kind, is_aws, is_file};

pub(crate) struct NewDialog {
    dialogs: Entity<Dialogs>,
    kind: &'static str,
    details: bool,
    search: Entity<InputState>,
    name: Entity<InputState>,
    database: Entity<InputState>,
    create: AsyncAction,
    top: bool,
    _subscriptions: Vec<Subscription>,
}

impl NewDialog {
    pub(crate) fn new(
        dialogs: Entity<Dialogs>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx));
        let name = cx.new(|cx| InputState::new(window, cx));
        let database = cx.new(|cx| InputState::new(window, cx));
        let subscriptions = [&search, &name, &database]
            .map(|input| {
                cx.subscribe(input, |this, input, event: &InputEvent, cx| match event {
                    InputEvent::Change => cx.notify(),
                    InputEvent::PressEnter { .. } if input != this.search => this.create(cx),
                    _ => {}
                })
            })
            .into();
        Self {
            dialogs,
            kind: "postgres",
            details: false,
            search,
            name,
            database,
            create: AsyncAction::default(),
            top: true,
            _subscriptions: subscriptions,
        }
    }

    pub(crate) fn set_top(&mut self, top: bool, cx: &mut Context<Self>) {
        if self.top != top {
            self.top = top;
            cx.notify();
        }
    }

    fn value(input: &Entity<InputState>, cx: &Context<Self>) -> String {
        input.read(cx).value().trim().to_owned()
    }

    fn can_create(&self, cx: &Context<Self>) -> bool {
        !Self::value(&self.name, cx).is_empty()
            && (!is_file(self.kind) || !Self::value(&self.database, cx).is_empty())
    }

    fn input(&self, cx: &Context<Self>) -> Input {
        let kind = self.kind;
        let (file, local) = (is_file(kind), is_file(kind) || is_aws(kind));
        let inherit = || "inherit".to_owned();
        Input {
            name: Self::value(&self.name, cx),
            kind: kind.to_owned(),
            color: "none".into(),
            mode: "fields".into(),
            host: (!local).then(|| "localhost".to_owned()),
            port: by_kind(kind).and_then(|e| e.port).filter(|_| !local),
            database: file.then(|| Self::value(&self.database, cx)),
            mcp_read_mode: "allow".into(),
            mcp_write_mode: "prompt".into(),
            mcp_ddl_mode: "deny".into(),
            mcp_auto_explain: true,
            mcp_review: McpReview {
                read: inherit(),
                write: inherit(),
                ddl: inherit(),
                masked: inherit(),
            },
            mcp_masked_mode: inherit(),
            mcp_statement_timeout_sec: 10,
            ..Input::default()
        }
    }

    /// Guards a double click: two creates in flight would write two files.
    fn create(&mut self, cx: &mut Context<Self>) {
        if !self.details || !self.can_create(cx) {
            return;
        }
        let input = self.input(cx);
        self.create.run(
            cx,
            |this| &mut this.create,
            |cx| client::call(CONNECTIONS_SERVICE_CREATE, (input,), cx).wait(),
            |created, this, cx| {
                let file = created.file.clone();
                Connections::shared(cx).update(cx, |c, cx| c.upsert(created, cx));
                this.dialogs.update(cx, |d, cx| {
                    d.close_new(cx);
                    d.open_file(&file, cx);
                });
            },
        );
    }

    fn browse(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let filter = |name: String, extensions: &[&str]| FileFilter {
            name,
            extensions: extensions.iter().map(|&e| e.to_owned()).collect(),
        };
        let args = FilesChooseOpenArgs {
            filters: vec![
                filter(
                    t(
                        cx,
                        studio::PROJECT_CONNECTION_DIALOG_SQLITE_FILTER_LABEL,
                        &[],
                    ),
                    &["sqlite", "sqlite3", "db", "db3"],
                ),
                filter(t(cx, studio::COMMON_ALL_FILES_LABEL, &[]), &["*"]),
            ],
            title: t(
                cx,
                studio::PROJECT_CONNECTION_DIALOG_DATABASE_PICKER_TITLE,
                &[],
            ),
        };
        let call = client::call(FILES_SERVICE_CHOOSE_OPEN, (args,), cx);
        cx.spawn_in(window, async move |this, cx| {
            let result = call.wait().await;
            this.update_in(cx, |this, window, cx| match result {
                Ok(chosen) => {
                    if let Some(file) = chosen.file.filter(|_| !chosen.canceled) {
                        this.database
                            .update(cx, |i, cx| i.set_value(file.path, window, cx));
                    }
                }
                Err(error) => {
                    this.create.fail(error);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn engines(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let query = Self::value(&self.search, cx).to_lowercase();
        let search_label = t(
            cx,
            studio::PROJECT_CONNECTION_DIALOG_ENGINE_SEARCH_PLACEHOLDER,
            &[],
        );
        let cards = ENGINES
            .iter()
            .filter(|e| e.label.to_lowercase().contains(&query))
            .map(|engine| {
                let checked = engine.kind == self.kind;
                let kind = engine.kind;
                mark(
                    format!("connection-kind-{kind}"),
                    div()
                        .id(kind)
                        .role(Role::RadioButton)
                        .aria_toggled(if checked {
                            Toggled::True
                        } else {
                            Toggled::False
                        })
                        .aria_label(engine.label)
                        .tab_index(0)
                        .flex()
                        .items_center()
                        .gap(px(lengths::S_2))
                        .p(px(lengths::S_3))
                        .border_1()
                        .rounded(px(lengths::S_2))
                        .border_color(if checked {
                            colours::FG.hsla()
                        } else {
                            colours::BORDER.hsla()
                        })
                        .when(checked, |el| el.bg(colours::SELECT.hsla()))
                        .hover(|el| el.bg(colours::BG_INPUT.hsla()))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.kind = kind;
                            this.details = true;
                            cx.notify();
                        }))
                        .child(mark(
                            "kind-icon",
                            div()
                                .size(px(16.0))
                                .text_color(engine.accent.hsla())
                                .child(icon("database").size(16.0)),
                        ))
                        .child(text(engine.label)),
                )
                .data("slot", "radio-group-card")
            });
        div()
            .flex()
            .flex_col()
            .gap(px(lengths::S_4))
            .child(search_field(
                "connection-engine-search",
                &self.search,
                search_label,
                t(cx, common::ACTION_CLOSE_LABEL, &[]),
            ))
            .child(mark(
                "connection-kind",
                div()
                    .id("connection-kind")
                    .role(Role::RadioGroup)
                    .grid()
                    .grid_cols(3)
                    .gap(px(lengths::S_2))
                    .children(cards),
            ))
            .into_any_element()
    }

    fn details(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let name_label = t(cx, common::FIELD_NAME_LABEL, &[]);
        let mut view = div().flex().flex_col().gap(px(lengths::S_4)).child(
            field(name_label.clone())
                .child(form_input("new-connection-name", &self.name).label(name_label)),
        );
        if is_file(self.kind) {
            let label = t(
                cx,
                studio::PROJECT_CONNECTION_DIALOG_DATABASE_FILE_LABEL,
                &[],
            );
            let browse = cx.listener(|this, _: &(), window, cx| this.browse(window, cx));
            view = view.child(
                field(label.clone()).child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(lengths::S_1))
                        .child(div().flex_1().min_w_0().child(
                            form_input("new-connection-database", &self.database).label(label),
                        ))
                        .child(
                            action_button("new-connection-browse")
                                .label(t(cx, studio::COMMON_BROWSE_LABEL, &[]))
                                .variant(ButtonVariant::Dialog)
                                .size(ButtonSize::KiraLg)
                                .on_press(move |window, cx| browse(&(), window, cx)),
                        ),
                ),
            );
        }
        if let Some(error) = self.create.error() {
            view = view.child(mark(
                "new-connection-error",
                alert(AlertVariant::Error).child(text(error.to_owned())),
            ));
        }
        view.into_any_element()
    }
}

impl Render for NewDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = match by_kind(self.kind).filter(|_| self.details) {
            Some(engine) => t(
                cx,
                studio::PROJECT_CONNECTION_DIALOG_NEW_KIND_TITLE_TITLE,
                &[("kind", engine.label.into())],
            ),
            None => t(
                cx,
                studio::PROJECT_CONNECTION_DIALOG_NEW_CONNECTION_TITLE,
                &[],
            ),
        };
        let dirty = !Self::value(&self.name, cx).is_empty();
        let body = if self.details {
            self.details(cx)
        } else {
            self.engines(cx)
        };
        let close = {
            let dialogs = self.dialogs.clone();
            move |_: &mut Window, cx: &mut gpui::App| dialogs.update(cx, |d, cx| d.close_new(cx))
        };
        let mut view = dialog(
            "new-connection-dialog",
            title,
            t(cx, common::ACTION_CLOSE_LABEL, &[]),
        )
        .size(DialogSize::Xxl)
        .fixed_height(true)
        .dirty(dirty)
        .top(self.top)
        .on_close(close)
        .body(body);
        if self.details {
            let back = cx.listener(|this, _: &(), _, cx| {
                this.details = false;
                cx.notify();
            });
            let create = cx.listener(|this, _: &(), _, cx| this.create(cx));
            view = view
                .footer(
                    action_button("new-connection-change-engine")
                        .label(t(
                            cx,
                            studio::PROJECT_CONNECTION_DIALOG_CHANGE_ENGINE_TITLE,
                            &[],
                        ))
                        .icon("chevron-left")
                        .variant(ButtonVariant::Dialog)
                        .size(ButtonSize::KiraLg)
                        .on_press(move |window, cx| back(&(), window, cx)),
                )
                .footer(div().flex_1())
                .footer(
                    action_button("new-connection-create")
                        .label(t(cx, common::ACTION_CREATE_LABEL, &[]))
                        .variant(ButtonVariant::DialogPrimary)
                        .size(ButtonSize::KiraLg)
                        .disabled(!self.can_create(cx))
                        .pending(self.create.pending())
                        .on_press(move |window, cx| create(&(), window, cx)),
                );
        }
        view
    }
}
