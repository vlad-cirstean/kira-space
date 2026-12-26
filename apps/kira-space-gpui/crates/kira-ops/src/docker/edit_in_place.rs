//! The half of the edit form the engine changes as the container runs.

use gpui::InteractiveElement as _;
use gpui::SharedString;
use kira_core::dialogs::context_menu::{Entry, MenuItem};
use kira_core::view::overlays::open_menu;
use kira_ui::Fit;
use kira_ui::controls::clipped;
use kira_ui::controls::tool_button;
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button};
use kira_ui::forms::{ToggleItem, form_checkbox, single_pick};
use kira_ui::layout::{column, row};
use kira_ui::mark::text;
use kira_ui::overlay::tooltip::tipped;
use kira_ui::scale::Space;
use kira_ui::scale::Width;
use kira_ui::style::KiraStyle as _;
use kira_wire::docker::EditNetwork;

use super::edit_diff::{Mode, Res, has_quota};
use super::edit_parts::prelude::*;
use super::edit_parts::{Control, Group, choice};

const RESTARTS: [&str; 4] = ["no", "always", "on-failure", "unless-stopped"];

impl EditView {
    pub(super) fn in_place_form(
        &mut self,
        ctx: Ctx,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some((base, draft)) = self
            .store
            .read(cx)
            .edits
            .drafts
            .get(&self.id)
            .map(|d| (d.base.in_place.clone(), d.in_place.clone()))
        else {
            return div().into_any_element();
        };
        let (was, now) = (&base.resources, &draft.resources);
        let engine_cpus = self
            .store
            .read(cx)
            .status(cx)
            .and_then(|s| s.engine.as_ref())
            .map(|e| e.cpus)
            .unwrap_or_default();
        let mut body = column(Space::S4);

        let name_label = t(cx, common::FIELD_NAME_LABEL, &[]);
        let control = Control::new("docker-edit-name", FieldId::Name, name_label.clone(), ctx)
            .invalid(ctx.errors.contains_key("name"));
        let control = self.input(control, window, cx);
        body = body.child(
            Group::new("name", name_label, base.name != draft.name)
                .error(ctx, "name")
                .draw(control, cx),
        );

        body = body.child(self.restart(ctx, &base.restart, &draft.restart, window, cx));

        let res_group = |res: Res, key: &'static str, cx: &gpui::App| {
            let mut group = Group::new(key, res.label(cx), res.changed(was, now))
                .error(ctx, &format!("resources.{}", res.key()));
            group.needs_recreate = res.mode(was, now) == Mode::Recreate;
            group
        };
        let invalid = |res: Res| ctx.errors.contains_key(&format!("resources.{}", res.key()));
        let default = t(cx, common::STATE_DEFAULT_OPTION, &[]);
        let quota = has_quota(now) || was.cpu_quota != 0;
        if quota {
            for (res, key, testid) in [
                (Res::CpuQuota, "cpuQuota", "docker-edit-cpu-quota"),
                (Res::CpuPeriod, "cpuPeriod", "docker-edit-cpu-period"),
            ] {
                let control = self.number(ctx, res, testid, String::new(), window, cx);
                let group = res_group(res, key, cx);
                body = body.child(group.draw(control, cx));
            }
        } else {
            let res = Res::NanoCpus;
            let label = res.label(cx);
            let no_limit = t(cx, docker::EDIT_NO_LIMIT_PLACEHOLDER, &[]);
            let control = Control::new("docker-edit-cpus", FieldId::Cpus, label.clone(), ctx)
                .placeholder(no_limit)
                .invalid(invalid(res));
            let control = self.input(control, window, cx);
            let changed = [Res::NanoCpus, Res::CpuQuota, Res::CpuPeriod]
                .iter()
                .any(|r| r.changed(was, now));
            let mut group = Group::new("cpus", label, changed).error(ctx, "resources.nanoCpus");
            group.needs_recreate = res.mode(was, now) == Mode::Recreate;
            if engine_cpus > 0 {
                let count = [("count", engine_cpus.into())];
                group = group.with_hint(t(cx, docker::EDIT_ENGINE_CPUS_HINT, &count));
            }
            body = body.child(group.draw(control, cx));
        }

        let res = Res::CpuShares;
        let testid = "docker-edit-cpu-shares";
        let control = self.number(ctx, res, testid, default.clone(), window, cx);
        let group = res_group(res, "cpuShares", cx);
        body = body.child(group.draw(control, cx));

        for (res, key, testid, example) in [
            (
                Res::CpusetCpus,
                "cpusetCpus",
                "docker-edit-cpuset-cpus",
                docker::EDIT_CPUSET_CPUS_EXAMPLE,
            ),
            (
                Res::CpusetMems,
                "cpusetMems",
                "docker-edit-cpuset-mems",
                docker::EDIT_CPUSET_MEMS_EXAMPLE,
            ),
        ] {
            let control = Control::new(testid, FieldId::CpuSet(res.key()), res.label(cx), ctx)
                .placeholder(t(cx, example, &[]))
                .invalid(invalid(res));
            let control = self.input(control, window, cx);
            let mut group = res_group(res, key, cx);
            if res == Res::CpusetCpus && engine_cpus > 0 {
                let params = [
                    ("count", engine_cpus.into()),
                    ("last", (engine_cpus - 1).into()),
                ];
                group = group.with_hint(t(cx, docker::EDIT_ENGINE_CPUSET_HINT, &params));
            }
            body = body.child(group.draw(control, cx));
        }

        for (res, key, testid) in [
            (Res::Memory, "memory", "docker-edit-memory"),
            (
                Res::MemoryReservation,
                "memoryReservation",
                "docker-edit-reservation",
            ),
            (Res::MemorySwap, "memorySwap", "docker-edit-swap"),
        ] {
            let control = self.size(ctx, res, testid, invalid(res), window, cx);
            let mut group = res_group(res, key, cx);
            if res == Res::MemorySwap {
                group = group.with_hint(t(cx, docker::EDIT_SWAP_HINT, &[]));
            }
            body = body.child(group.draw(control, cx));
        }

        for (res, key, testid, placeholder) in [
            (
                Res::BlkioWeight,
                "blkioWeight",
                "docker-edit-blkio",
                default.clone(),
            ),
            (
                Res::PidsLimit,
                "pidsLimit",
                "docker-edit-pids",
                t(cx, docker::EDIT_UNLIMITED_LABEL, &[]),
            ),
        ] {
            let control = self.number(ctx, res, testid, placeholder, window, cx);
            let group = res_group(res, key, cx);
            body = body.child(group.draw(control, cx));
        }

        body = body.child(self.networks(ctx, &base.networks, &draft.networks, window, cx));
        mark("docker-edit-inplace", body).into_any_element()
    }

    /// A limit that is a plain number.
    fn number(
        &mut self,
        ctx: Ctx,
        res: Res,
        testid: &'static str,
        placeholder: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let path = format!("resources.{}", res.key());
        let control = Control::new(testid, FieldId::Number(res.key()), res.label(cx), ctx)
            .placeholder(placeholder)
            .invalid(ctx.errors.contains_key(&path));
        self.input(control, window, cx)
    }

    fn restart(
        &mut self,
        ctx: Ctx,
        base: &kira_wire::docker::RestartPolicy,
        now: &kira_wire::docker::RestartPolicy,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut control = row(Space::S3).child(choice(
            "docker-edit-restart",
            &RESTARTS,
            &now.name,
            ctx.disabled,
            |draft, value| {
                value.clone_into(&mut draft.in_place.restart.name);
                if value != "on-failure" {
                    draft.in_place.restart.max_retries = 0;
                }
            },
            cx,
        ));
        if now.name == "on-failure" {
            let label = t(cx, docker::EDIT_RETRIES_PLACEHOLDER, &[]);
            let retries = Control::new(
                "docker-edit-restart-retries",
                FieldId::Retries,
                label.clone(),
                ctx,
            )
            .placeholder(label)
            .fit(Fit::Wide(Width::W24));
            control = control.child(self.input(retries, window, cx));
        }
        Group::new(
            "restart",
            t(cx, docker::FIELD_RESTART_POLICY_LABEL, &[]),
            base != now,
        )
        .error(ctx, "restart")
        .draw(control, cx)
    }

    /// An amount in MiB or GiB; the swap one may also be unlimited.
    fn size(
        &mut self,
        ctx: Ctx,
        res: Res,
        testid: &'static str,
        invalid: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        const GIB: i64 = 1024 * 1024 * 1024;
        let mut resources = self
            .store
            .read(cx)
            .edits
            .drafts
            .get(&self.id)
            .map(|d| d.in_place.resources.clone())
            .unwrap_or_default();
        let value = res.number_mut(&mut resources).map_or(0, |n| *n);
        let gib = *self
            .gib
            .entry(res.key())
            .or_insert(value >= GIB && value % GIB == 0);
        let unlimited = value == -1;
        let no_limit = t(cx, docker::EDIT_NO_LIMIT_PLACEHOLDER, &[]);
        let mut amount = Control::new(testid, FieldId::Size(res.key()), res.label(cx), ctx)
            .placeholder(no_limit)
            .invalid(invalid)
            .fit(Fit::Wide(Width::W24));
        amount.disabled |= unlimited;
        let amount = self.input(amount, window, cx);
        let units = [
            ("mb", t(cx, docker::UNIT_MIB_OPTION, &[])),
            ("gb", t(cx, docker::UNIT_GIB_OPTION, &[])),
        ]
        .map(|(value, label)| ToggleItem {
            value: SharedString::new_static(value),
            label: label.into(),
            icon: None,
        });
        let picked = SharedString::new_static(if gib { "gb" } else { "mb" });
        let weak = cx.weak_entity();
        let pick = move |value: SharedString, _: &mut gpui::Window, cx: &mut gpui::App| {
            weak.update(cx, |this, cx| {
                this.gib.insert(res.key(), value == "gb");
                cx.notify();
            })
            .ok();
        };
        let unit = single_pick(format!("{testid}-unit"), units.to_vec(), picked, pick)
            .read_only(ctx.disabled || unlimited);
        let mut row = row(Space::S3).child(amount).child(unit);
        if res == Res::MemorySwap {
            let weak = cx.weak_entity();
            let check = form_checkbox(
                format!("{testid}-unlimited"),
                t(cx, docker::EDIT_UNLIMITED_LABEL, &[]),
            )
            .checked(unlimited)
            .disabled(ctx.disabled)
            .on_change(move |on, _, cx| {
                weak.update(cx, |this, cx| {
                    this.change_draft(
                        |d| d.in_place.resources.memory_swap = if on { -1 } else { 0 },
                        cx,
                    );
                })
                .ok();
            });
            row = row.child(check);
        }
        row.into_any_element()
    }

    fn networks(
        &mut self,
        ctx: Ctx,
        base: &[EditNetwork],
        now: &[EditNetwork],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let store = self.store.read(cx);
        let locked = store
            .edits
            .drafts
            .get(&self.id)
            .map(|d| d.base.network_mode.as_str())
            .is_some_and(|m| m == "host" || m == "none" || m.starts_with("container:"));
        let available: Vec<String> = store
            .networks(cx)
            .iter()
            .map(|n| n.name.clone())
            .filter(|n| !now.iter().any(|x| &x.name == n))
            .collect();
        let fixed = ctx.disabled || locked;
        let mut list = column(Space::S2);
        for (i, network) in now.iter().enumerate() {
            let name = network.name.clone();
            let placeholder = t(cx, docker::EDIT_ALIASES_PLACEHOLDER, &[]);
            let mut aliases = Control::new(
                "docker-edit-network-aliases",
                FieldId::Aliases(name.clone()),
                placeholder.clone(),
                ctx,
            )
            .placeholder(placeholder)
            .invalid(ctx.errors.contains_key("networks"))
            .fit(Fit::Grow);
            aliases.disabled = fixed || matches!(name.as_str(), "bridge" | "host" | "none");
            let aliases = self.input(aliases, window, cx);
            let address = if network.ipv4.is_empty() {
                &network.ipv6
            } else {
                &network.ipv4
            };
            let weak = cx.weak_entity();
            let removed = name.clone();
            let remove = tool_button(
                "docker-edit-network-remove",
                "trash",
                t(cx, docker::EDIT_DETACH_TOOLTIP, &[]),
            )
            .focus_key(format!("docker-edit-network-remove-{i}"))
            .disabled(fixed)
            .on_press(move |_, cx| {
                weak.update(cx, |this, cx| {
                    this.change_draft(|d| d.in_place.networks.retain(|n| n.name != removed), cx);
                })
                .ok();
            });
            let mut line = row(Space::S3)
                .child(clipped(name.clone()).wide(Width::W40).flex_none())
                .child(aliases);
            if !address.is_empty() {
                line = line.child(tipped(
                    SharedString::from(format!("docker-edit-address-{name}")),
                    "docker-edit-network-address",
                    t(cx, docker::EDIT_STATIC_ADDRESS_TOOLTIP, &[]),
                    div().flex_none(),
                    text(address.clone()),
                ));
            }
            let line = line
                .child(remove)
                .id(SharedString::from(format!("docker-edit-network-{name}")));
            list = list.child(mark("docker-edit-network", line).data("name", name));
        }
        let attach = self.attach.clone().filter(|a| available.contains(a));
        let label = attach
            .clone()
            .unwrap_or_else(|| t(cx, docker::EDIT_ATTACH_NETWORK_OPTION, &[]));
        let weak = cx.weak_entity();
        let select = action_button("docker-edit-network-select")
            .label(label)
            .variant(ButtonVariant::Toolbar)
            .disabled(fixed)
            .on_press_at(move |drawn, window, cx| {
                let items = available
                    .iter()
                    .map(|name| {
                        let (weak, picked) = (weak.clone(), name.clone());
                        let entry = Entry {
                            id: name.clone().into(),
                            test_id: Some(format!("docker-edit-network-option-{name}").into()),
                            label: name.clone().into(),
                            ..Entry::default()
                        };
                        MenuItem::item(entry, move |cx| {
                            let picked = picked.clone();
                            weak.update(cx, |this, cx| {
                                this.attach = Some(picked);
                                cx.notify();
                            })
                            .ok();
                        })
                    })
                    .collect();
                open_menu(window, drawn.bottom_left(), items, cx);
            });
        let weak = cx.weak_entity();
        let add = action_button("docker-edit-network-add")
            .icon("plug")
            .label(t(cx, common::ACTION_ATTACH_LABEL, &[]))
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::Kira)
            .disabled(fixed || attach.is_none())
            .on_press(move |_, cx| {
                weak.update(cx, |this, cx| {
                    let Some(name) = this.attach.take() else {
                        return;
                    };
                    this.change_draft(
                        |d| {
                            d.in_place.networks.push(EditNetwork {
                                name,
                                ..EditNetwork::default()
                            });
                        },
                        cx,
                    );
                })
                .ok();
            });
        list = list.child(row(Space::S3).child(select).child(add));
        let changed = base.len() != now.len()
            || now.iter().any(|n| {
                base.iter()
                    .find(|b| b.name == n.name)
                    .is_none_or(|b| b.aliases != n.aliases)
            });
        let hint = if locked {
            docker::EDIT_NETWORK_LOCKED_HINT
        } else {
            docker::EDIT_ALIASES_CHANGE_HINT
        };
        Group::new(
            "networks",
            t(cx, docker::FIELD_NETWORKS_LABEL, &[]),
            changed,
        )
        .error(ctx, "networks")
        .with_hint(t(cx, hint, &[]))
        .draw(mark("docker-edit-networks", list), cx)
    }
}
