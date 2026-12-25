//! The detail of an image, a volume or a network, and the raw JSON block.

use gpui::{
    AnyElement, App, ClipboardItem, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, Styled as _, Window, div, px,
};
use kira_core::text::t;
use kira_i18n::format::{bytes, display_value};
use kira_i18n::messages::catalog::{common, docker};
use kira_ui::controls::{
    BadgeVariant, ButtonVariant, KeyValueColumns, KeyValueDensity, Tone, action_button, badge,
    key_value_list, status_dot,
};
use kira_ui::icon;
use kira_ui::mark::{mark, text};
use kira_ui::style::{KiraStyle as _, TextSize, Truncate};
use kira_ui::tokens::lengths;

use super::common::{date_time, icon_button, muted, section};
use super::detail::scroller;
use super::store::{DetailTab, Docker, Kind, Selection};
use super::{short_id, state_tone};

/// The raw JSON of an object with a button that copies it.
pub(super) fn inspect_block(raw: &str, _: &mut Window, cx: &mut App) -> AnyElement {
    let copied = raw.to_owned();
    let copy = icon_button(
        "docker-inspect-copy",
        "copy",
        t(cx, common::ACTION_COPY_AS_JSON_LABEL, &[]),
    )
    .on_press(move |_, cx| {
        cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
    });
    mark(
        "docker-inspect",
        div()
            .flex()
            .flex_col()
            .gap(px(lengths::S_2))
            .child(div().flex().justify_end().child(copy))
            .child(mark(
                "docker-inspect-json",
                div().text_scale(TextSize::Sm).child(text(raw.to_owned())),
            )),
    )
    .into_any_element()
}

struct Facts {
    title: String,
    glyph: &'static str,
    kind: String,
    rows: Vec<(String, String)>,
    used_by: Vec<String>,
}

fn facts(docker_store: &Docker, selection: &Selection, cx: &App) -> Facts {
    let id = selection.id.as_str();
    let row = |label, value: String| (t(cx, label, &[]), value);
    let named = |name: Option<&str>| {
        name.filter(|n| !n.is_empty() && *n != "<none>:<none>")
            .map_or_else(|| short_id(id).to_owned(), str::to_owned)
    };
    match selection.kind {
        Kind::Volume => {
            let volume = docker_store.volumes(cx).iter().find(|v| v.name == id);
            let mut rows = Vec::new();
            if let Some(v) = volume {
                rows = vec![
                    row(docker::RESOURCE_DRIVER_LABEL, v.driver.clone()),
                    row(docker::RESOURCE_MOUNT_POINT_LABEL, v.mountpoint.clone()),
                    row(docker::RESOURCE_SCOPE_LABEL, v.scope.clone()),
                    row(common::CREATED_LABEL, display_value(Some(&v.created))),
                ];
                let mut labels: Vec<_> = v.labels.iter().collect();
                labels.sort();
                rows.extend(labels.into_iter().map(|(k, value)| {
                    let label = t(
                        cx,
                        docker::RESOURCE_LABEL_KEY_LABEL,
                        &[("key", k.clone().into())],
                    );
                    (label, value.clone())
                }));
            }
            Facts {
                title: id.to_owned(),
                glyph: "database",
                kind: t(cx, docker::RESOURCE_VOLUME_LABEL, &[]),
                rows,
                used_by: volume.map(|v| v.used_by.clone()).unwrap_or_default(),
            }
        }
        Kind::Network => {
            let network = docker_store.networks(cx).iter().find(|n| n.id == id);
            let rows = network.map_or_else(Vec::new, |n| {
                let internal = if n.internal {
                    docker::RESOURCE_YES_OPTION
                } else {
                    docker::RESOURCE_NO_OPTION
                };
                vec![
                    row(docker::RESOURCE_DRIVER_LABEL, n.driver.clone()),
                    row(docker::RESOURCE_SCOPE_LABEL, n.scope.clone()),
                    row(
                        docker::RESOURCE_SUBNETS_LABEL,
                        display_value(Some(&n.subnets.join(", "))),
                    ),
                    row(docker::RESOURCE_INTERNAL_LABEL, t(cx, internal, &[])),
                ]
            });
            Facts {
                title: named(network.map(|n| n.name.as_str())),
                glyph: "globe",
                kind: t(cx, common::FIELD_NETWORK_LABEL, &[]),
                rows,
                used_by: network.map(|n| n.used_by.clone()).unwrap_or_default(),
            }
        }
        Kind::Image | Kind::Container => {
            let image = docker_store.images(cx).iter().find(|i| i.id == id);
            let rows = image.map_or_else(Vec::new, |i| {
                let tags = if i.tags.is_empty() {
                    "<none>".to_owned()
                } else {
                    i.tags.join(", ")
                };
                vec![
                    row(docker::RESOURCE_TAGS_LABEL, tags),
                    row(common::FIELD_ID_LABEL, i.id.clone()),
                    row(docker::FIELD_SIZE_LABEL, bytes(i.size as f64)),
                    row(
                        common::CREATED_LABEL,
                        display_value(date_time(i.created * 1000, cx).as_deref()),
                    ),
                ]
            });
            // The image list carries only a count, so who uses it comes from the containers.
            let used_by = docker_store
                .containers(cx)
                .iter()
                .filter(|c| c.image_id == id)
                .map(|c| c.id.clone())
                .collect();
            Facts {
                title: named(image.and_then(|i| i.tags.first()).map(String::as_str)),
                glyph: "package",
                kind: t(cx, docker::FIELD_IMAGE_LABEL, &[]),
                rows,
                used_by,
            }
        }
    }
}

pub(super) fn resource_detail(
    store: &Entity<Docker>,
    selection: &Selection,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let docker_store = store.read(cx);
    let found = facts(docker_store, selection, cx);
    let users: Vec<(String, String, Tone)> = found
        .used_by
        .iter()
        .map(|id| {
            let container = docker_store.containers(cx).iter().find(|c| &c.id == id);
            (
                id.clone(),
                container.map_or_else(|| short_id(id).to_owned(), |c| c.name.clone()),
                container.map_or(Tone::Muted, |c| state_tone(&c.state)),
            )
        })
        .collect();
    let raw = docker_store
        .inspect()
        .and_then(|query| query.state(cx).data.map(|r| r.raw.clone()));

    let header = div()
        .flex()
        .items_center()
        .gap(px(lengths::S_3))
        .child(icon(found.glyph).size(16.0))
        .child(mark(
            "docker-resource-title",
            div()
                .flex_none()
                .max_w(px(480.0))
                .truncated(Truncate::End)
                .text_scale(TextSize::Lg)
                .child(text(found.title)),
        ))
        .child(
            badge("docker-resource-kind")
                .variant(BadgeVariant::Default)
                .label(found.kind),
        );
    let used: AnyElement = if users.is_empty() {
        mark(
            "docker-used-by-empty",
            muted(t(cx, docker::RESOURCE_NO_CONTAINERS_EMPTY_HINT, &[])),
        )
        .into_any_element()
    } else {
        let rows = users.into_iter().map(|(id, name, tone)| {
            let store = store.clone();
            action_button("docker-used-by")
                .focus_key(format!("docker-used-by-{id}"))
                .name(name.clone())
                .variant(ButtonVariant::Ghost)
                .content(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(lengths::S_3))
                        .child(status_dot(tone, false, None))
                        .child(text(SharedString::from(name))),
                )
                .on_press(move |_, cx| {
                    let selection = Selection {
                        kind: Kind::Container,
                        id: id.clone(),
                    };
                    store.update(cx, |s, cx| {
                        s.select(Some(selection), DetailTab::Overview, cx);
                    });
                })
        });
        div().flex().flex_col().children(rows).into_any_element()
    };
    let mut body = div()
        .flex()
        .flex_col()
        .gap(px(lengths::S_4))
        .child(header)
        .child(section(
            t(cx, common::DETAILS_TITLE, &[]),
            key_value_list(KeyValueDensity::Default, KeyValueColumns::Auto, found.rows)
                .data_values(),
        ))
        .child(section(t(cx, docker::RESOURCE_USED_BY_TITLE, &[]), used));
    if let Some(raw) = raw {
        body = body.child(section(
            t(cx, common::RAW_LABEL, &[]),
            inspect_block(&raw, window, cx),
        ));
    }
    let pane = div()
        .id("docker-resource-detail-pane")
        .size_full()
        .child(scroller("docker-resource-pane", body));
    mark("docker-resource-detail", pane)
        .data("kind", selection.kind.key())
        .into_any_element()
}
