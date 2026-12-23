//! Settings > File types: which files the OS opens with the app. The OS owns the state, so it is
//! read on open and written at once, outside the draft.

use std::collections::HashSet;

use gpui::{
    AnyElement, App, Context, IntoElement, ParentElement as _, Render, Styled as _, Subscription,
    Window, div, px,
};
use kira_core::behaviour::action::AsyncAction;
use kira_core::text::t;
use kira_i18n::messages::catalog::{common, space};
use kira_query::client::{self, Keep};
use kira_query::error::error_text;
use kira_query::key::{Key, Prefix};
use kira_query::query::Query;
use kira_ui::controls::{AlertVariant, alert, disclosure};
use kira_ui::forms::form_switch;
use kira_ui::mark::{mark, text};
use kira_ui::tokens::lengths;
use kira_wire::bridge::{FILE_HANDLERS_SERVICE_SET, FILE_HANDLERS_SERVICE_STATUS};
use kira_wire::filehandlers::{ExtStatus, Group, SetArgs, StatusResult};

use super::muted;

pub(crate) struct FileTypesPane {
    status: Option<Query<StatusResult>>,
    set: AsyncAction,
    /// Types the OS could not give back to their previous app.
    unrestored: Vec<String>,
    open: HashSet<String>,
    _subscription: Option<Subscription>,
}

impl FileTypesPane {
    pub(crate) fn new(cx: &mut Context<Self>) -> Self {
        let status = Key::new(FILE_HANDLERS_SERVICE_STATUS, &[(); 0])
            .ok()
            .map(|key| Query::new(&key, Keep::Idle, cx));
        let subscription = status.as_ref().map(|q| q.observe(cx));
        Self {
            status,
            set: AsyncAction::default(),
            unrestored: Vec::new(),
            open: HashSet::new(),
            _subscription: subscription,
        }
    }

    fn write(&mut self, exts: Vec<String>, on: bool, cx: &mut Context<Self>) {
        let call = client::call(FILE_HANDLERS_SERVICE_SET, (SetArgs { exts, on },), cx);
        self.set.run(
            cx,
            |this| &mut this.set,
            move |_| call.wait(),
            |result, this, cx| {
                this.unrestored = result.unrestored;
                client::invalidate(&Prefix::service("FileHandlersService"), cx);
            },
        );
    }

    fn switch(
        &self,
        testid: String,
        label: String,
        on: bool,
        disabled: bool,
        exts: Vec<String>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let weak = cx.weak_entity();
        form_switch(testid, label)
            .checked(on)
            .disabled(disabled || self.set.pending())
            .on_change(move |on: bool, _: &mut Window, cx: &mut App| {
                let exts = exts.clone();
                weak.update(cx, |this, cx| this.write(exts, on, cx)).ok();
            })
            .into_any_element()
    }

    fn row(&self, ext: &ExtStatus, cx: &mut Context<Self>) -> AnyElement {
        let name = ext.ext.clone();
        let handler = match (ext.state.as_str(), &ext.handler) {
            ("unavailable", _) => t(
                cx,
                space::SETTINGS_FILE_TYPES_HANDLER_UNAVAILABLE_LABEL,
                &[],
            ),
            ("none", _) | (_, None) => t(cx, common::STATE_NONE_OPTION, &[]),
            (_, Some(app)) => app.name.clone(),
        };
        let label = t(
            cx,
            space::SETTINGS_FILE_TYPES_EXT_TOGGLE_LABEL,
            &[("ext", name.clone().into())],
        );
        let switch = self.switch(
            format!("file-types-ext-{name}"),
            label,
            ext.state == "self",
            ext.state == "unavailable",
            vec![name.clone()],
            cx,
        );
        mark(
            format!("file-types-row-{name}"),
            div()
                .flex()
                .items_center()
                .gap(px(lengths::S_3))
                .child(switch)
                .child(
                    div()
                        .font_family("monospace")
                        .child(text(format!(".{name}"))),
                )
                .child(div().flex_1())
                .child(mark(
                    format!("file-types-handler-{name}"),
                    div().child(muted(handler)),
                )),
        )
        .data("state", ext.state.clone())
        .into_any_element()
    }

    fn group(&self, group: &Group, cx: &mut Context<Self>) -> AnyElement {
        let id = group.id.clone();
        let available: Vec<String> = group
            .extensions
            .iter()
            .filter(|e| e.state != "unavailable")
            .map(|e| e.ext.clone())
            .collect();
        let selves = group
            .extensions
            .iter()
            .filter(|e| e.state == "self")
            .count();
        let on = !available.is_empty() && selves == available.len();
        let label = t(
            cx,
            if id == "code" {
                space::SETTINGS_FILE_TYPES_GROUP_CODE_LABEL
            } else {
                space::SETTINGS_FILE_TYPES_GROUP_DATA_LABEL
            },
            &[],
        );
        let empty = available.is_empty();
        let switch = self.switch(
            format!("file-types-switch-{id}"),
            label.clone(),
            on,
            empty,
            available,
            cx,
        );
        let mut head = div().flex().flex_col().child(text(label));
        if selves > 0 && !on {
            head = head.child(mark(
                format!("file-types-some-{id}"),
                div().child(muted(t(
                    cx,
                    space::SETTINGS_FILE_TYPES_SOME_STATUS,
                    &[("count", selves.into())],
                ))),
            ));
        }
        let open = self.open.contains(&id);
        let rows: Vec<AnyElement> = if open {
            group.extensions.iter().map(|e| self.row(e, cx)).collect()
        } else {
            Vec::new()
        };
        let weak = cx.weak_entity();
        let key = id.clone();
        let extensions = disclosure(format!("file-types-disclosure-{id}-toggle"))
            .label(t(
                cx,
                space::SETTINGS_FILE_TYPES_EXTENSIONS_LABEL,
                &[("count", group.extensions.len().into())],
            ))
            .open(open)
            .on_toggle(move |open, _, cx| {
                weak.update(cx, |this, cx| {
                    if open {
                        this.open.insert(key.clone());
                    } else {
                        this.open.remove(&key);
                    }
                    cx.notify();
                })
                .ok();
            })
            .children(rows);
        mark(
            format!("file-types-group-{id}"),
            div()
                .flex()
                .flex_col()
                .gap(px(lengths::S_2))
                .child(
                    div()
                        .flex()
                        .items_start()
                        .gap(px(lengths::S_3))
                        .child(switch)
                        .child(head),
                )
                .child(mark(
                    format!("file-types-disclosure-{id}"),
                    div().child(extensions),
                )),
        )
        .into_any_element()
    }
}

impl Render for FileTypesPane {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.status.as_ref().map(|q| q.state(cx));
        let status = state.as_ref().and_then(|s| s.data).cloned();
        let failed = state.as_ref().and_then(|s| s.error).map(error_text);
        let mut view = div().flex().flex_col().gap(px(lengths::S_4)).child(muted(t(
            cx,
            space::SETTINGS_FILE_TYPES_DESCRIPTION,
            &[],
        )));
        if status.as_ref().is_some_and(|s| !s.supported) {
            return view.child(mark(
                "file-types-unsupported",
                alert(AlertVariant::Info).child(text(t(
                    cx,
                    space::SETTINGS_FILE_TYPES_UNSUPPORTED_BODY,
                    &[],
                ))),
            ));
        }
        let groups = status.map(|s| s.groups).unwrap_or_default();
        let mut extensions = groups.iter().flat_map(|g| &g.extensions).peekable();
        if extensions.peek().is_some() && extensions.all(|e| e.state == "unavailable") {
            view = view.child(mark(
                "file-types-unregistered",
                alert(AlertVariant::Warn).child(text(t(
                    cx,
                    space::SETTINGS_FILE_TYPES_UNREGISTERED_BODY,
                    &[],
                ))),
            ));
        }
        if !self.unrestored.is_empty() {
            let exts = self.unrestored.join(", ");
            view = view.child(mark(
                "file-types-unrestored",
                alert(AlertVariant::Warn).child(text(t(
                    cx,
                    space::SETTINGS_FILE_TYPES_UNRESTORED_BODY,
                    &[("exts", exts.into())],
                ))),
            ));
        }
        if let Some(failed) = failed {
            view = view.child(mark(
                "file-types-load-error",
                alert(AlertVariant::Error).child(text(failed)),
            ));
        }
        if let Some(error) = self.set.error() {
            view = view.child(mark(
                "file-types-set-error",
                alert(AlertVariant::Error).child(text(error.to_owned())),
            ));
        }
        for group in &groups {
            view = view.child(self.group(group, cx));
        }
        view
    }
}
