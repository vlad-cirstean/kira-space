//! Settings > Hosts: the remote hosts and what can be done to each. It acts on the service at once,
//! outside the dialog's draft.

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, AnyWindowHandle, App, AppContext as _, ClipboardItem, Context, Entity, IntoElement,
    ParentElement as _, Render, Styled as _, Subscription, WeakEntity, Window, div, px,
};
use gpui_component::input::{InputEvent, InputState, TextareaState};
use gpui_component::select::{SelectEvent, SelectState};
use kira_core::announce::announce;
use kira_core::behaviour::action::AsyncAction;
use kira_core::dialogs::context_menu::{Entry, MenuItem};
use kira_core::hosts::{HostList, state_dot, state_label};
use kira_core::text::t;
use kira_core::timer::Interval;
use kira_core::view::dialog_host::{DialogHost, DialogView, discard_and_close};
use kira_core::view::overlays::open_menu;
use kira_i18n::format::join_sentences;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, space};
use kira_query::client::{self, Call, Keep};
use kira_query::key::{Key, Prefix};
use kira_query::query::Query;
use kira_ui::controls::{
    AlertVariant, ButtonSize, ButtonVariant, action_button, alert, empty_state,
};
use kira_ui::forms::{Choice, SelectSize, field, form_input, form_select, form_textarea};
use kira_ui::mark::{mark, text};
use kira_ui::overlay::{DialogSize, dialog};
use kira_ui::tokens::{colours, lengths};
use kira_wire::bridge::{
    HOSTS_SERVICE_ADD, HOSTS_SERVICE_BUILD, HOSTS_SERVICE_BUILD_LOG, HOSTS_SERVICE_RECREATE,
    HOSTS_SERVICE_REMOVE, HOSTS_SERVICE_START, HOSTS_SERVICE_STOP, HOSTS_SERVICE_UPDATE,
    HostFieldsArgs, HostIdArgs, HostView, UpdateHostArgs, WORK_SERVICE_ASK_STOP_ALL, WorkHostArgs,
};
use kira_wire::hosts::ImageSpec;
use serde::de::DeserializeOwned;

use super::{ask, muted};

/// The largest setup script the service stores.
const SCRIPT_MAX_BYTES: usize = 64 * 1024;
const LOG_POLL: Duration = Duration::from_secs(1);
const CUSTOM: &str = "custom";
const KIRA_DEV: &str = "kira-dev";

const STARTABLE: [&str; 4] = ["absent", "stopped", "offline", "error"];
const STOPPABLE: [&str; 4] = ["connected", "reconnecting", "offline", "error"];
const BUSY: [&str; 2] = ["building", "starting"];

#[derive(Clone, Copy)]
enum Act {
    Build,
    Start,
    Stop,
    Recreate,
    Remove,
    AskStopAll,
}

pub(crate) struct HostsPane {
    list: Entity<HostList>,
    /// One action's failure shows at a time, named after the host it ran on.
    acted: AsyncAction,
    acted_on: String,
    editor: Entity<DialogHost<EditDialog>>,
    log: Entity<DialogHost<LogDialog>>,
    _subscription: Subscription,
}

/// What a row menu entry does, once the menu has let go of the window.
type RowRun = Box<dyn Fn(&mut Window, &mut App)>;

impl HostsPane {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let list = HostList::shared(cx);
        let _subscription = cx.observe(&list, |_, _, cx| cx.notify());
        Self {
            list,
            acted: AsyncAction::default(),
            acted_on: String::new(),
            editor: cx.new(|cx| DialogHost::new(window, cx)),
            log: cx.new(|cx| DialogHost::new(window, cx)),
            _subscription,
        }
    }

    fn send<T: DeserializeOwned + 'static>(&mut self, call: Call<T>, cx: &mut Context<Self>) {
        self.acted.run_latest(
            cx,
            |this| &mut this.acted,
            move |_| call.wait(),
            |_, _, _| {},
        );
        cx.notify();
    }

    fn act(&mut self, id: String, name: String, act: Act, cx: &mut Context<Self>) {
        self.acted_on = name;
        let args = (HostIdArgs { id: id.clone() },);
        match act {
            Act::Build => self.send(client::call(HOSTS_SERVICE_BUILD, args, cx), cx),
            Act::Start => self.send(client::call(HOSTS_SERVICE_START, args, cx), cx),
            Act::Stop => self.send(client::call(HOSTS_SERVICE_STOP, args, cx), cx),
            Act::Recreate => self.send(client::call(HOSTS_SERVICE_RECREATE, args, cx), cx),
            Act::Remove => self.send(client::call(HOSTS_SERVICE_REMOVE, args, cx), cx),
            Act::AskStopAll => {
                let args = (WorkHostArgs { host: id },);
                self.send(client::call(WORK_SERVICE_ASK_STOP_ALL, args, cx), cx);
            }
        }
    }

    fn edit(&mut self, host: Option<HostView>, window: &mut Window, cx: &mut Context<Self>) {
        self.editor.update(cx, |editor, cx| {
            editor.open(
                |owner, window, cx| EditDialog::new(owner, host, window, cx),
                window,
                cx,
            );
        });
    }

    fn show_log(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let list = self.list.clone();
        self.log.update(cx, |log, cx| {
            log.open(
                |owner, _, cx| LogDialog::new(owner, list, id, cx),
                window,
                cx,
            );
        });
    }

    fn items(
        &self,
        host: &HostView,
        handle: AnyWindowHandle,
        cx: &mut Context<Self>,
    ) -> Vec<MenuItem> {
        let busy = BUSY.contains(&host.state.as_str());
        let pane = cx.weak_entity();
        let item = |id: &'static str,
                    label: Message,
                    danger: bool,
                    disabled: bool,
                    cx: &App,
                    run: RowRun| {
            let entry = Entry {
                id: id.into(),
                test_id: Some(format!("host-action-{id}").into()),
                label: t(cx, label, &[]).into(),
                disabled,
                ..Entry::default()
            };
            let run = Rc::<dyn Fn(&mut Window, &mut App)>::from(run);
            MenuItem::action(entry, None, danger, move |cx| {
                let run = run.clone();
                // The menu is still drawing: the action takes the window once it is free.
                cx.defer(move |cx| {
                    handle.update(cx, |_, window, cx| run(window, cx)).ok();
                });
            })
        };
        let run_now = |act: Act| {
            let (pane, id, name) = (pane.clone(), host.id.clone(), host.name.clone());
            Box::new(move |_: &mut Window, cx: &mut App| {
                let (id, name) = (id.clone(), name.clone());
                pane.update(cx, |pane, cx| pane.act(id, name, act, cx)).ok();
            }) as RowRun
        };
        let asked = |act: Act, title: Message, body: String, confirm: Message| {
            let (pane, id, name) = (pane.clone(), host.id.clone(), host.name.clone());
            Box::new(move |window: &mut Window, cx: &mut App| {
                let (pane, id, name) = (pane.clone(), id.clone(), name.clone());
                let (title, confirm) = (t(cx, title, &[]), t(cx, confirm, &[]));
                ask(title, body.clone(), confirm, window, cx, move |cx| {
                    pane.update(cx, |pane, cx| pane.act(id, name, act, cx)).ok();
                });
            }) as RowRun
        };
        let named =
            |message: Message, cx: &App| t(cx, message, &[("name", host.name.as_str().into())]);

        let mut out = vec![item(
            "build",
            space::SETTINGS_HOSTS_ACTION_BUILD_LABEL,
            false,
            busy,
            cx,
            run_now(Act::Build),
        )];
        if STARTABLE.contains(&host.state.as_str()) {
            out.push(item(
                "start",
                common::ACTION_START_LABEL,
                false,
                busy,
                cx,
                run_now(Act::Start),
            ));
        }
        if STOPPABLE.contains(&host.state.as_str()) {
            let body = named(space::SETTINGS_HOSTS_STOP_CONFIRM_BODY, cx);
            out.push(item(
                "stop",
                common::ACTION_STOP_LABEL,
                false,
                false,
                cx,
                asked(
                    Act::Stop,
                    space::SETTINGS_HOSTS_STOP_CONFIRM_TITLE,
                    body,
                    common::ACTION_STOP_LABEL,
                ),
            ));
        }
        if host.recreate_pending {
            let body = named(space::SETTINGS_HOSTS_RECREATE_CONFIRM_BODY, cx);
            out.push(item(
                "recreate",
                space::SETTINGS_HOSTS_ACTION_RECREATE_LABEL,
                false,
                false,
                cx,
                asked(
                    Act::Recreate,
                    space::SETTINGS_HOSTS_RECREATE_CONFIRM_TITLE,
                    body,
                    space::SETTINGS_HOSTS_RECREATE_CONFIRM_CONFIRM,
                ),
            ));
        }
        if host.state == "connected" {
            out.push(item(
                "stop-work",
                space::SETTINGS_HOSTS_ACTION_STOP_WORK_LABEL,
                false,
                false,
                cx,
                run_now(Act::AskStopAll),
            ));
        }
        {
            let (pane, id) = (pane.clone(), host.id.clone());
            out.push(item(
                "log",
                space::SETTINGS_HOSTS_ACTION_BUILD_LOG_LABEL,
                false,
                false,
                cx,
                Box::new(move |window, cx| {
                    let id = id.clone();
                    pane.update(cx, |pane, cx| pane.show_log(id, window, cx))
                        .ok();
                }),
            ));
        }
        {
            let (pane, host) = (pane.clone(), host.clone());
            out.push(item(
                "edit",
                common::ACTION_EDIT_LABEL,
                false,
                false,
                cx,
                Box::new(move |window, cx| {
                    let host = host.clone();
                    pane.update(cx, |pane, cx| pane.edit(Some(host), window, cx))
                        .ok();
                }),
            ));
        }
        let body = join_sentences(&[
            &named(space::SETTINGS_HOSTS_REMOVE_CONFIRM_BODY, cx),
            &t(cx, common::CONFIRM_IRREVERSIBLE_BODY, &[]),
        ]);
        out.push(item(
            "remove",
            common::ACTION_REMOVE_LABEL,
            true,
            false,
            cx,
            asked(
                Act::Remove,
                space::SETTINGS_HOSTS_REMOVE_CONFIRM_TITLE,
                body,
                common::ACTION_REMOVE_LABEL,
            ),
        ));
        out
    }

    fn row(&self, host: &HostView, cx: &mut Context<Self>) -> AnyElement {
        let id = host.id.clone();
        let image = if host.image.kind == CUSTOM {
            host.image.base.clone()
        } else {
            t(cx, space::HOSTS_IMAGE_KIRA_DEV_OPTION, &[])
        };
        let mut status = div().flex().flex_col().child(
            div()
                .flex()
                .items_center()
                .gap(px(lengths::S_2))
                .child(state_dot(&host.state, cx))
                .child(text(t(cx, state_label(&host.state), &[]))),
        );
        if host.state == "error" && !host.reason.is_empty() {
            status = status.child(mark(
                "host-reason",
                div()
                    .text_color(colours::ERROR.hsla())
                    .child(text(host.reason.clone())),
            ));
        }
        if host.recreate_pending {
            let pending = t(cx, space::SETTINGS_HOSTS_RECREATE_PENDING_STATUS, &[]);
            status = status.child(mark("host-recreate-pending", div().child(muted(pending))));
        }
        let name = t(
            cx,
            space::SETTINGS_HOSTS_MENU_ARIA,
            &[("name", host.name.as_str().into())],
        );
        let pane = cx.weak_entity();
        let target = id.clone();
        let menu = action_button(format!("host-menu-{id}"))
            .icon("ellipsis")
            .name(name)
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::KiraIcon)
            .on_press(move |window, cx| {
                let Ok(Some(items)) = pane.update(cx, |pane, cx| {
                    let host = pane.list.read(cx).get(&target, cx).cloned();
                    host.map(|host| pane.items(&host, window.window_handle(), cx))
                }) else {
                    return;
                };
                open_menu(window, window.mouse_position(), items, cx);
            });
        mark(
            format!("host-row-{id}"),
            line()
                .child(column(mark(
                    "host-name",
                    div().child(text(host.name.clone())),
                )))
                .child(column(div().child(text(t(
                    cx,
                    common::PRODUCT_DOCKER_LABEL,
                    &[],
                )))))
                .child(column(mark(
                    "host-image",
                    div().font_family("monospace").child(text(image)),
                )))
                .child(column(mark(
                    "host-runner",
                    div()
                        .font_family("monospace")
                        .child(text(host.runner_version.clone())),
                )))
                .child(column(
                    mark("host-state", status).data("host-state", host.state.clone()),
                ))
                .child(div().flex_none().child(menu)),
        )
        .into_any_element()
    }
}

fn line() -> gpui::Div {
    div()
        .flex()
        .items_start()
        .gap(px(lengths::S_3))
        .py(px(lengths::S_1))
}

fn column(content: impl IntoElement) -> gpui::Div {
    div().flex_1().min_w_0().child(content)
}

impl Render for HostsPane {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let list = self.list.read(cx);
        let hosts = list.all(cx).to_vec();
        let loaded = list.loaded(cx);
        let failure = list.error(cx).or_else(|| {
            let error = self.acted.error()?;
            Some(if self.acted_on.is_empty() {
                error.to_owned()
            } else {
                let args = [
                    ("name", self.acted_on.as_str().into()),
                    ("error", error.into()),
                ];
                t(cx, space::SETTINGS_HOSTS_FAILURE_ERROR, &args)
            })
        });
        let pane = cx.weak_entity();
        let add = action_button("hosts-add")
            .label(t(cx, space::SETTINGS_HOSTS_ADD_LABEL, &[]))
            .variant(ButtonVariant::DialogPrimary)
            .size(ButtonSize::KiraLg)
            .on_press(move |window, cx| {
                pane.update(cx, |pane, cx| pane.edit(None, window, cx)).ok();
            });
        let mut view = div()
            .flex()
            .flex_col()
            .gap(px(lengths::S_3))
            .child(muted(t(cx, space::SETTINGS_HOSTS_DESCRIPTION, &[])))
            .child(muted(t(cx, space::SETTINGS_HOSTS_SIGN_IN_HINT, &[])));
        if let Some(failure) = failure {
            view = view.child(mark(
                "hosts-pane-error",
                alert(AlertVariant::Error).child(text(failure)),
            ));
        }
        view = view.child(div().flex().child(add));
        if loaded && hosts.is_empty() {
            view = view.child(mark(
                "hosts-empty",
                div().child(empty_state(t(cx, space::SETTINGS_HOSTS_EMPTY, &[])).icon("vm")),
            ));
        } else if loaded {
            let head = [
                common::FIELD_NAME_LABEL,
                common::FIELD_KIND_LABEL,
                space::HOSTS_FIELD_IMAGE_LABEL,
                space::HOSTS_FIELD_RUNNER_LABEL,
                common::FIELD_STATUS_LABEL,
            ]
            .map(|label| column(muted(t(cx, label, &[]))));
            let rows: Vec<AnyElement> = hosts.iter().map(|host| self.row(host, cx)).collect();
            view = view.child(mark(
                "hosts-table",
                div()
                    .flex()
                    .flex_col()
                    .child(line().children(head).child(div().w(px(24.0))))
                    .children(rows),
            ));
        }
        view.child(self.editor.clone()).child(self.log.clone())
    }
}

struct EditDialog {
    owner: WeakEntity<DialogHost<EditDialog>>,
    host: Option<HostView>,
    name: Entity<InputState>,
    kind: Entity<SelectState<Vec<Choice>>>,
    base: Entity<InputState>,
    script: Entity<TextareaState>,
    depth: Entity<InputState>,
    custom: bool,
    saving: AsyncAction,
    top: bool,
    _subscriptions: Vec<Subscription>,
}

impl DialogView for EditDialog {
    fn set_top(&mut self, top: bool) {
        self.top = top;
    }
}

impl EditDialog {
    fn new(
        owner: WeakEntity<DialogHost<Self>>,
        host: Option<HostView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let image = host.as_ref().map(|h| h.image.clone()).unwrap_or_default();
        let custom = image.kind == CUSTOM;
        let input = |value: String, window: &mut Window, cx: &mut Context<Self>| {
            cx.new(|cx| InputState::new(window, cx).default_value(value))
        };
        let name = input(
            host.as_ref().map(|h| h.name.clone()).unwrap_or_default(),
            window,
            cx,
        );
        let base = input(image.base.clone(), window, cx);
        let depth = host.as_ref().and_then(|h| h.seed_depth);
        let depth = input(depth.map(|d| d.to_string()).unwrap_or_default(), window, cx);
        let script =
            cx.new(|cx| TextareaState::new(window, cx).default_value(image.setup_script.clone()));
        let options = kind_options(cx);
        let picked = options.get(usize::from(custom)).map(|c| c.0.clone());
        let kind = cx.new(|cx| {
            let mut state = SelectState::new(options, None, window, cx);
            if let Some(picked) = picked {
                state.set_selected_value(&picked, window, cx);
            }
            state
        });
        let changed =
            |_: &mut Self, _: Entity<InputState>, event: &InputEvent, cx: &mut Context<Self>| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            };
        let subscriptions = vec![
            cx.subscribe(&name, changed),
            cx.subscribe(&base, changed),
            cx.subscribe(&depth, changed),
            cx.observe(&script, |_, _, cx| cx.notify()),
            cx.subscribe(&kind, |this, _, event: &SelectEvent<Vec<Choice>>, cx| {
                let SelectEvent::Confirm(Some(value)) = event else {
                    return;
                };
                this.custom = kind_options(cx).get(1).is_some_and(|c| c.0 == *value);
                cx.notify();
            }),
        ];
        Self {
            owner,
            host,
            name,
            kind,
            base,
            script,
            depth,
            custom,
            saving: AsyncAction::default(),
            top: true,
            _subscriptions: subscriptions,
        }
    }

    /// The typed depth; `Err` for text that is not a positive whole number.
    fn typed_depth(&self, cx: &App) -> Result<Option<i64>, ()> {
        let typed = self.depth.read(cx).value();
        match typed.trim() {
            "" => Ok(None),
            digits => digits.parse().ok().filter(|n| *n > 0).map(Some).ok_or(()),
        }
    }

    fn fields(&self, cx: &App) -> Option<HostFieldsArgs> {
        let name = self.name.read(cx).value().trim().to_owned();
        let base = self.base.read(cx).value().trim().to_owned();
        let setup_script = self.script.read(cx).value().to_string();
        let seed_depth = self.typed_depth(cx).ok()?;
        if name.is_empty()
            || (self.custom && base.is_empty())
            || setup_script.len() > SCRIPT_MAX_BYTES
        {
            return None;
        }
        Some(HostFieldsArgs {
            name,
            image: ImageSpec {
                kind: if self.custom { CUSTOM } else { KIRA_DEV }.to_owned(),
                base: if self.custom { base } else { String::new() },
                setup_script,
            },
            seed_depth,
        })
    }

    fn dirty(&self, cx: &App) -> bool {
        let held = self.host.as_ref();
        let image = held.map(|h| h.image.clone()).unwrap_or_default();
        let depth = held.and_then(|h| h.seed_depth).map(|d| d.to_string());
        self.name.read(cx).value() != held.map(|h| h.name.as_str()).unwrap_or_default()
            || self.custom != (image.kind == CUSTOM)
            || self.base.read(cx).value() != image.base.as_str()
            || self.script.read(cx).value() != image.setup_script.as_str()
            || self.depth.read(cx).value() != depth.unwrap_or_default().as_str()
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(fields) = self.fields(cx) else {
            return;
        };
        let call = match &self.host {
            Some(host) => {
                let args = UpdateHostArgs {
                    id: host.id.clone(),
                    name: fields.name,
                    image: fields.image,
                    seed_depth: fields.seed_depth,
                };
                client::call(HOSTS_SERVICE_UPDATE, (args,), cx)
            }
            None => client::call(HOSTS_SERVICE_ADD, (fields,), cx),
        };
        let (owner, handle) = (self.owner.clone(), window.window_handle());
        self.saving.run(
            cx,
            |this| &mut this.saving,
            move |_| call.wait(),
            move |_, _, cx| {
                cx.defer(move |cx| {
                    handle
                        .update(cx, |_, window, cx| {
                            owner.update(cx, |host, cx| host.close(window, cx)).ok();
                        })
                        .ok();
                });
            },
        );
        cx.notify();
    }
}

fn kind_options(cx: &App) -> Vec<Choice> {
    [
        space::HOSTS_IMAGE_KIRA_DEV_OPTION,
        space::HOSTS_IMAGE_CUSTOM_OPTION,
    ]
    .map(|label| Choice(t(cx, label, &[]).into()))
    .to_vec()
}

impl Render for EditDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dirty = self.dirty(cx);
        let valid = self.fields(cx).is_some();
        let title = if self.host.is_some() {
            space::HOSTS_EDIT_EDIT_TITLE_TITLE
        } else {
            space::HOSTS_EDIT_ADD_TITLE_TITLE
        };
        let label = |message: Message| t(cx, message, &[]);
        let owner = self.owner.clone();
        let close = move |window: &mut Window, cx: &mut App| {
            owner.update(cx, |host, cx| host.close(window, cx)).ok();
        };
        let options: Vec<_> = kind_options(cx).into_iter().map(|c| c.0).collect();
        let weak = cx.weak_entity();
        let save = move |window: &mut Window, cx: &mut App| {
            weak.update(cx, |this, cx| this.save(window, cx)).ok();
        };
        let example = label(space::HOSTS_EDIT_DOCKERFILE_EXAMPLE);
        let copied = label(space::HOSTS_EDIT_COPIED_ANNOUNCE);
        let mut view = dialog(
            "host-edit-dialog",
            label(title),
            label(common::ACTION_CLOSE_LABEL),
        )
        .close_testid("host-edit-close")
        .size(DialogSize::Md)
        .top(self.top)
        .dirty(dirty)
        .on_close(close)
        .on_discard(discard_and_close(self.owner.clone()))
        .body(
            field(label(common::FIELD_NAME_LABEL)).child(form_input("host-edit-name", &self.name)),
        )
        .body(
            field(label(space::HOSTS_FIELD_IMAGE_LABEL)).child(form_select(
                "host-edit-kind",
                &self.kind,
                label(space::HOSTS_FIELD_IMAGE_LABEL),
                SelectSize::Kira,
                false,
                false,
                &options,
            )),
        );
        if self.custom {
            view = view.body(
                field(label(space::HOSTS_FIELD_BASE_LABEL))
                    .description(label(space::HOSTS_FIELD_BASE_HINT))
                    .child(form_input("host-edit-base", &self.base)),
            );
        }
        view = view
            .body(
                field(label(space::HOSTS_FIELD_SCRIPT_LABEL))
                    .description(label(space::HOSTS_FIELD_SCRIPT_HINT))
                    .child(form_textarea("host-edit-script", &self.script)),
            )
            .body(
                field(label(space::HOSTS_FIELD_SEED_DEPTH_LABEL))
                    .description(label(space::HOSTS_FIELD_SEED_DEPTH_HINT))
                    .child(form_input("host-edit-seed-depth", &self.depth)),
            );
        if self.host.is_some() {
            view = view.body(muted(label(space::HOSTS_EDIT_IMAGE_CHANGE_HINT)));
        }
        if let Some(error) = self.saving.error() {
            view = view.body(mark(
                "host-edit-error",
                alert(AlertVariant::Error).child(text(error.to_owned())),
            ));
        }
        view.footer(
            action_button("host-edit-copy-example")
                .label(label(space::HOSTS_EDIT_COPY_EXAMPLE_LABEL))
                .variant(ButtonVariant::Link)
                .on_press(move |_, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(example.clone()));
                    announce(copied.clone(), cx);
                }),
        )
        .footer(
            action_button("host-edit-save")
                .label(label(common::ACTION_SAVE_LABEL))
                .variant(ButtonVariant::DialogPrimary)
                .size(ButtonSize::KiraLg)
                .disabled(!valid || self.saving.pending())
                .on_press(save),
        )
    }
}

struct LogDialog {
    owner: WeakEntity<DialogHost<LogDialog>>,
    list: Entity<HostList>,
    id: String,
    log: Option<Query<String>>,
    top: bool,
    _tick: Interval,
    _subscriptions: Vec<Subscription>,
}

impl DialogView for LogDialog {
    fn set_top(&mut self, top: bool) {
        self.top = top;
    }
}

impl LogDialog {
    fn new(
        owner: WeakEntity<DialogHost<Self>>,
        list: Entity<HostList>,
        id: String,
        cx: &mut Context<Self>,
    ) -> Self {
        let args = HostIdArgs { id: id.clone() };
        let log = Key::new(HOSTS_SERVICE_BUILD_LOG, &(args,))
            .ok()
            .map(|key| Query::new(&key, Keep::WhileOpen, cx));
        let mut subscriptions: Vec<Subscription> =
            log.as_ref().map(|q| q.observe(cx)).into_iter().collect();
        subscriptions.push(cx.observe(&list, |_, _, cx| cx.notify()));
        // The log follows the build while the image builds.
        let tick = Interval::new(LOG_POLL, cx, |this: &mut Self, cx| {
            let building = this
                .list
                .read(cx)
                .get(&this.id, cx)
                .is_some_and(|host| host.state == "building");
            if building {
                client::invalidate(&Prefix::method(HOSTS_SERVICE_BUILD_LOG), cx);
            }
        });
        Self {
            owner,
            list,
            id,
            log,
            top: true,
            _tick: tick,
            _subscriptions: subscriptions,
        }
    }
}

impl Render for LogDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = self
            .log
            .as_ref()
            .and_then(|log| log.state(cx).data.cloned())
            .unwrap_or_default();
        let body = if content.is_empty() {
            mark(
                "host-build-log-empty",
                div().child(muted(t(cx, space::HOSTS_BUILD_LOG_EMPTY, &[]))),
            )
            .into_any_element()
        } else {
            mark(
                "host-build-log-text",
                div().font_family("monospace").child(text(content)),
            )
            .into_any_element()
        };
        let owner = self.owner.clone();
        dialog(
            "host-build-log",
            t(cx, space::HOSTS_BUILD_LOG_TITLE, &[]),
            t(cx, common::ACTION_CLOSE_LABEL, &[]),
        )
        .close_testid("host-build-log-close")
        .size(DialogSize::Lg)
        .top(self.top)
        .on_close(move |window, cx| {
            owner.update(cx, |host, cx| host.close(window, cx)).ok();
        })
        .body(body)
    }
}
