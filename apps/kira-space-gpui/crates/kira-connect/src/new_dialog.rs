//! New connection: pick an engine, name it; the file is written with engine defaults. Everything
//! else is edited in the file, which opens next.

use kira_ui::Space;
use kira_ui::column;
use kira_ui::spacer;
use std::rc::Rc;

use crate::dialogs::{Layered, guarded};
use gpui::{
    AnyElement, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    Subscription, Window,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::behaviour::action::{AsyncAction, held};
use kira_core::dialogs::confirm::Tone;
use kira_core::text::t;
use kira_core::view::dialog_host::{framed, primary_button, submits};
use kira_i18n::messages::catalog::{common, studio};
use kira_query::client;
use kira_studio::Connections;
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button, error_alert};
use kira_ui::forms::{field, form_input};
use kira_ui::overlay::DialogSize;
use kira_wire::bridge::CONNECTIONS_SERVICE_CREATE;
use kira_wire::connections::Input;
use kira_wire::model::McpReview;

use crate::dialogs::Dialogs;
use crate::engines::{Pick, by_kind, choose_sqlite, database_row, engine_grid, is_aws, is_file};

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
        let placeholder = t(
            cx,
            studio::PROJECT_CONNECTION_DIALOG_ENGINE_SEARCH_PLACEHOLDER,
            &[],
        );
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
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
        if !self.details || !self.can_create(cx) || self.create.pending() {
            return;
        }
        let input = self.input(cx);
        self.create.run(
            cx,
            |this| &mut this.create,
            |cx| {
                let call = client::call(CONNECTIONS_SERVICE_CREATE, (input,), cx);
                held(cx, call.wait(), |result, cx| {
                    if let Ok(created) = result {
                        let created = created.clone();
                        Connections::shared(cx).update(cx, |c, cx| c.upsert(created, cx));
                    }
                })
            },
            |created, this, cx| {
                let file = created.file;
                this.dialogs.update(cx, |d, cx| {
                    d.close_new(cx);
                    d.open_file(&file, cx);
                });
            },
        );
    }

    fn browse(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        choose_sqlite(window, cx, |this, chosen, window, cx| match chosen {
            Ok(path) => this
                .database
                .update(cx, |i, cx| i.set_value(path, window, cx)),
            Err(error) => {
                this.create.fail(error);
                cx.notify();
            }
        });
    }

    fn engines(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity().downgrade();
        let pick: Pick = Rc::new(move |kind, _, cx| {
            this.update(cx, |this, cx| {
                this.kind = kind;
                this.details = true;
                cx.notify();
            })
            .ok();
        });
        engine_grid(&self.search, self.kind, &pick, cx).into_any_element()
    }

    fn details(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let name_label = t(cx, common::FIELD_NAME_LABEL, &[]);
        let mut view = column(Space::S4).child(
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
                field(label.clone()).child(database_row(
                    form_input("new-connection-database", &self.database).label(label),
                    action_button("new-connection-browse")
                        .label(t(cx, studio::COMMON_BROWSE_LABEL, &[]))
                        .variant(ButtonVariant::Dialog)
                        .size(ButtonSize::KiraLg)
                        .on_press(move |window, cx| browse(&(), window, cx)),
                )),
            );
        }
        view = view.children(error_alert(
            "new-connection-error",
            self.create.error().map(str::to_owned),
        ));
        view.into_any_element()
    }
}

impl NewDialog {
    fn close(&mut self, cx: &mut Context<Self>) {
        self.dialogs.update(cx, |d, cx| d.close_new(cx));
    }
}

impl Layered for NewDialog {
    fn top(&mut self) -> &mut bool {
        &mut self.top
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
        let mut view = framed("new-connection-dialog", title, cx)
            .close_testid("new-connection-close")
            .size(DialogSize::Xxl)
            .fixed_height(true)
            .dirty(dirty)
            .top(self.top)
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
                .footer(spacer())
                .footer(
                    primary_button(
                        "new-connection-create",
                        t(cx, common::ACTION_CREATE_LABEL, &[]),
                        Tone::Primary,
                    )
                    .disabled(!self.can_create(cx))
                    .pending(self.create.pending())
                    .on_press(move |window, cx| create(&(), window, cx)),
                );
        }
        let view = guarded(view, Self::close, cx);
        submits(view, |this: &mut Self, _, cx| this.create(cx), cx)
    }
}
