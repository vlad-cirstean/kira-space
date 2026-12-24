//! The half of the edit form that needs a new container.

use gpui::{
    AnyElement, Context, IntoElement, ParentElement as _, SharedString, Styled as _, Window, div,
    px,
};
use kira_core::text::t;
use kira_i18n::messages::catalog::{common, docker};
use kira_ui::forms::form_checkbox;
use kira_ui::mark::mark;
use kira_ui::tokens::lengths;
use kira_wire::docker::{EditMount, PortBinding};

use super::edit_form::FieldId;
use super::edit_parts::{Control, Group, choice, row, rows};
use super::edit_store::Draft;
use super::edit_view::{Ctx, EditView};

const PROTOCOLS: [&str; 3] = ["tcp", "udp", "sctp"];
const MOUNT_TYPES: [&str; 2] = ["volume", "bind"];

impl EditView {
    pub(super) fn recreate_form(
        &mut self,
        ctx: Ctx,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some((base, now, labels)) = self.store.read(cx).edits.drafts.get(&self.id).map(|d| {
            (
                d.base.recreate.clone(),
                d.recreate.clone(),
                d.labels.clone(),
            )
        }) else {
            return div().into_any_element();
        };
        let mut body = div().flex().flex_col().gap(px(lengths::S_4));

        let default = t(cx, docker::EDIT_IMAGE_DEFAULT_PLACEHOLDER, &[]);
        let scalars = [
            (
                "image",
                "docker-edit-image",
                FieldId::Image,
                docker::FIELD_IMAGE_LABEL,
                base.image != now.image,
                Some(docker::EDIT_IMAGE_PRESENT_HINT),
                String::new(),
            ),
            (
                "user",
                "docker-edit-user",
                FieldId::User,
                common::USER_LABEL,
                base.user != now.user,
                None,
                default,
            ),
            (
                "hostname",
                "docker-edit-hostname",
                FieldId::Hostname,
                docker::EDIT_HOSTNAME_LABEL,
                base.hostname != now.hostname,
                Some(docker::EDIT_HOSTNAME_HINT),
                String::new(),
            ),
            (
                "entrypoint",
                "docker-edit-entrypoint",
                FieldId::Entrypoint,
                docker::EDIT_ENTRYPOINT_LABEL,
                base.entrypoint != now.entrypoint,
                None,
                String::new(),
            ),
            (
                "cmd",
                "docker-edit-cmd",
                FieldId::Cmd,
                docker::EDIT_COMMAND_LABEL,
                base.cmd != now.cmd,
                None,
                String::new(),
            ),
        ];
        for (key, testid, id, label, changed, hint, placeholder) in scalars {
            let path = format!("recreate.{key}");
            let label = t(cx, label, &[]);
            let control = Control::new(testid, id, label.clone(), ctx)
                .placeholder(placeholder)
                .invalid(ctx.errors.contains_key(&path));
            let control = self.input(control, window, cx);
            let mut group = Group::new(key, label, changed).error(ctx, &path);
            if let Some(hint) = hint {
                group = group.hint(t(cx, hint, &[]));
            }
            body = body.child(group.draw(control, cx));
        }

        let env = self.pairs(
            ctx,
            PairList {
                testid: "docker-edit-env",
                prefix: "env",
                len: now.env.len(),
                ids: |i| (FieldId::EnvKey(i), FieldId::EnvValue(i)),
                key_placeholder: docker::EDIT_ENV_KEY_EXAMPLE,
                add_label: common::ACTION_ADD_VARIABLE_LABEL,
                add: |d| d.recreate.env.push("=".to_owned()),
                remove: |d, i| {
                    d.recreate.env.remove(i);
                },
                invalid: ctx.errors.contains_key("recreate.env"),
            },
            window,
            cx,
        );
        body = body.child(
            Group::new(
                "env",
                t(cx, common::FIELD_ENVIRONMENT_LABEL, &[]),
                base.env != now.env,
            )
            .error(ctx, "recreate.env")
            .draw(env, cx),
        );

        let label_rows = self.pairs(
            ctx,
            PairList {
                testid: "docker-edit-labels",
                prefix: "label",
                len: labels.len(),
                ids: |i| (FieldId::LabelKey(i), FieldId::LabelValue(i)),
                key_placeholder: common::FIELD_KEY_LABEL,
                add_label: docker::EDIT_ADD_LABEL_LABEL,
                add: |d| {
                    if !d.labels.iter().any(|l| l.0.is_empty()) {
                        d.labels.push((String::new(), String::new()));
                        d.collect_labels();
                    }
                },
                remove: |d, i| {
                    d.labels.remove(i);
                    d.collect_labels();
                },
                invalid: false,
            },
            window,
            cx,
        );
        body = body.child(
            Group::new(
                "labels",
                t(cx, common::FIELD_LABELS_LABEL, &[]),
                base.labels != now.labels,
            )
            .draw(label_rows, cx),
        );

        let ports = self.ports(ctx, &now.ports, window, cx);
        body = body.child(
            Group::new(
                "ports",
                t(cx, docker::FIELD_PORTS_LABEL, &[]),
                base.ports != now.ports,
            )
            .error(ctx, "recreate.ports")
            .draw(ports, cx),
        );

        let mounts = self.mounts(ctx, &now.mounts, window, cx);
        body = body.child(
            Group::new(
                "mounts",
                t(cx, docker::FIELD_MOUNTS_LABEL, &[]),
                base.mounts != now.mounts,
            )
            .error(ctx, "recreate.mounts")
            .draw(mounts, cx),
        );

        for (key, list, changed) in [
            ("capAdd", &now.cap_add, base.cap_add != now.cap_add),
            ("capDrop", &now.cap_drop, base.cap_drop != now.cap_drop),
        ] {
            let adds = key == "capAdd";
            let control = self.caps(ctx, adds, list.len(), window, cx);
            let label = if adds {
                docker::EDIT_CAP_ADD_LABEL
            } else {
                docker::EDIT_CAP_DROP_LABEL
            };
            body = body.child(Group::new(key, t(cx, label, &[]), changed).draw(control, cx));
        }
        mark("docker-edit-recreate", body).into_any_element()
    }

    /// Key and value rows.
    fn pairs(
        &mut self,
        ctx: Ctx,
        list: PairList,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let key_label = t(cx, common::FIELD_KEY_LABEL, &[]);
        let value_label = t(cx, common::FIELD_VALUE_LABEL, &[]);
        let mut items = Vec::with_capacity(list.len);
        for i in 0..list.len {
            let (key_id, value_id) = (list.ids)(i);
            let testid = format!("docker-edit-{}-key", list.prefix);
            let key = Control::new(testid, key_id, key_label.clone(), ctx)
                .placeholder(t(cx, list.key_placeholder, &[]))
                .invalid(list.invalid);
            let key = self.input(key, window, cx);
            let testid = format!("docker-edit-{}-value", list.prefix);
            let value = Control::new(testid, value_id, value_label.clone(), ctx)
                .placeholder(value_label.clone());
            let value = self.input(value, window, cx);
            let content = div()
                .flex()
                .items_center()
                .gap(px(lengths::S_2))
                .child(div().w(px(160.0)).flex_none().child(key))
                .child(div().flex_1().min_w_0().child(value));
            let remove = list.remove;
            items.push(row(
                list.testid,
                i,
                content,
                ctx.disabled,
                move |d| remove(d, i),
                cx,
            ));
        }
        let add_label = t(cx, list.add_label, &[]);
        rows(list.testid, items, add_label, ctx.disabled, list.add, cx)
    }

    fn ports(
        &mut self,
        ctx: Ctx,
        ports: &[PortBinding],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut items = Vec::with_capacity(ports.len());
        for (i, port) in ports.iter().enumerate() {
            let placeholder = t(cx, docker::EDIT_CONTAINER_PORT_PLACEHOLDER, &[]);
            let container = Control::new(
                "docker-edit-port-container",
                FieldId::PortContainer(i),
                placeholder.clone(),
                ctx,
            )
            .placeholder(placeholder)
            .invalid(ctx.errors.contains_key("recreate.ports"));
            let container = self.input(container, window, cx);
            let proto = choice(
                suffixed("docker-edit-port-proto", i),
                &PROTOCOLS,
                &port.proto,
                ctx.disabled,
                move |d, value| {
                    if let Some(port) = d.recreate.ports.get_mut(i) {
                        value.clone_into(&mut port.proto);
                    }
                },
                cx,
            );
            let ip_label = t(cx, docker::EDIT_HOST_IP_PLACEHOLDER, &[]);
            let ip = Control::new(
                "docker-edit-port-ip",
                FieldId::PortIp(i),
                ip_label.clone(),
                ctx,
            )
            .placeholder(ip_label);
            let ip = self.input(ip, window, cx);
            let host_label = t(cx, docker::EDIT_HOST_PORT_PLACEHOLDER, &[]);
            let host = Control::new(
                "docker-edit-port-host",
                FieldId::PortHost(i),
                host_label.clone(),
                ctx,
            )
            .placeholder(host_label);
            let host = self.input(host, window, cx);
            let content = div()
                .flex()
                .items_center()
                .gap(px(lengths::S_2))
                .child(div().w(px(96.0)).child(container))
                .child(proto)
                .child(div().w(px(160.0)).child(ip))
                .child(div().w(px(96.0)).child(host));
            items.push(row(
                "docker-edit-ports",
                i,
                content,
                ctx.disabled,
                move |d| {
                    d.recreate.ports.remove(i);
                },
                cx,
            ));
        }
        let add_label = t(cx, docker::EDIT_ADD_PORT_LABEL, &[]);
        rows(
            "docker-edit-ports",
            items,
            add_label,
            ctx.disabled,
            |d| {
                d.recreate.ports.push(PortBinding {
                    container_port: 80,
                    proto: "tcp".to_owned(),
                    ..PortBinding::default()
                });
            },
            cx,
        )
    }

    fn mounts(
        &mut self,
        ctx: Ctx,
        mounts: &[EditMount],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut items = Vec::with_capacity(mounts.len());
        for (i, mount) in mounts.iter().enumerate() {
            let kind = choice(
                suffixed("docker-edit-mount-type", i),
                &MOUNT_TYPES,
                &mount.r#type,
                ctx.disabled,
                move |d, value| {
                    if let Some(mount) = d.recreate.mounts.get_mut(i) {
                        value.clone_into(&mut mount.r#type);
                    }
                },
                cx,
            );
            let source = Control::new(
                "docker-edit-mount-source",
                FieldId::MountSource(i),
                t(cx, docker::EDIT_MOUNT_SOURCE_LABEL, &[]),
                ctx,
            )
            .placeholder(t(cx, docker::EDIT_MOUNT_SOURCE_PLACEHOLDER, &[]));
            let source = self.input(source, window, cx);
            let target = Control::new(
                "docker-edit-mount-target",
                FieldId::MountTarget(i),
                t(cx, docker::EDIT_MOUNT_TARGET_LABEL, &[]),
                ctx,
            )
            .placeholder(t(cx, docker::EDIT_MOUNT_TARGET_EXAMPLE, &[]));
            let target = self.input(target, window, cx);
            let weak = cx.weak_entity();
            let read_only = form_checkbox(
                suffixed("docker-edit-mount-ro", i),
                t(cx, docker::EDIT_READ_ONLY_SHORT_EXAMPLE, &[]),
            )
            .checked(mount.read_only)
            .disabled(ctx.disabled)
            .on_change(move |on, _, cx| {
                weak.update(cx, |this, cx| {
                    this.change_draft(
                        |d| {
                            if let Some(mount) = d.recreate.mounts.get_mut(i) {
                                mount.read_only = on;
                            }
                        },
                        cx,
                    );
                })
                .ok();
            });
            let content = div()
                .flex()
                .items_center()
                .gap(px(lengths::S_2))
                .child(kind)
                .child(div().flex_1().min_w_0().child(source))
                .child(div().flex_1().min_w_0().child(target))
                .child(div().flex_none().child(read_only));
            items.push(row(
                "docker-edit-mounts",
                i,
                content,
                ctx.disabled,
                move |d| {
                    d.recreate.mounts.remove(i);
                },
                cx,
            ));
        }
        let add_label = t(cx, docker::EDIT_ADD_MOUNT_LABEL, &[]);
        rows(
            "docker-edit-mounts",
            items,
            add_label,
            ctx.disabled,
            |d| {
                d.recreate.mounts.push(EditMount {
                    r#type: "volume".to_owned(),
                    target: "/".to_owned(),
                    ..EditMount::default()
                });
            },
            cx,
        )
    }

    fn caps(
        &mut self,
        ctx: Ctx,
        adds: bool,
        len: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (testid, input, add_label, placeholder) = if adds {
            (
                "docker-edit-cap-add",
                "docker-edit-cap-add-input",
                docker::EDIT_ADD_CAP_LABEL,
                docker::EDIT_CAP_ADD_EXAMPLE,
            )
        } else {
            (
                "docker-edit-cap-drop",
                "docker-edit-cap-drop-input",
                docker::EDIT_DROP_CAP_LABEL,
                docker::EDIT_CAP_DROP_EXAMPLE,
            )
        };
        let add_label = t(cx, add_label, &[]);
        let mut items = Vec::with_capacity(len);
        for i in 0..len {
            let id = if adds {
                FieldId::CapAdd(i)
            } else {
                FieldId::CapDrop(i)
            };
            let control = Control::new(input, id, add_label.clone(), ctx).placeholder(t(
                cx,
                placeholder,
                &[],
            ));
            let control = self.input(control, window, cx);
            items.push(row(
                testid,
                i,
                div().child(control),
                ctx.disabled,
                move |d| {
                    let list = if adds {
                        &mut d.recreate.cap_add
                    } else {
                        &mut d.recreate.cap_drop
                    };
                    list.remove(i);
                },
                cx,
            ));
        }
        rows(
            testid,
            items,
            add_label,
            ctx.disabled,
            move |d| {
                let list = if adds {
                    &mut d.recreate.cap_add
                } else {
                    &mut d.recreate.cap_drop
                };
                list.push(String::new());
            },
            cx,
        )
    }
}

/// A list of key and value rows: what each row edits and how rows come and go.
struct PairList {
    testid: &'static str,
    prefix: &'static str,
    len: usize,
    ids: fn(usize) -> (FieldId, FieldId),
    key_placeholder: kira_i18n::message::Message,
    add_label: kira_i18n::message::Message,
    add: fn(&mut Draft),
    remove: fn(&mut Draft, usize),
    invalid: bool,
}

/// The web's test id for the first row's control; later rows keep their own focus.
fn suffixed(testid: &str, row: usize) -> SharedString {
    if row == 0 {
        testid.to_owned().into()
    } else {
        format!("{testid}-{row}").into()
    }
}
