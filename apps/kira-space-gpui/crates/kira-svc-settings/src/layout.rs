//! The panel layout of the app: stored over defaults, patched, written whole.

use std::collections::BTreeMap;

use kira_service::ServiceError;
use kira_svc_store::Connection;
use kira_wire::model;
use serde::Serialize;

use crate::leaves::{Leaves, leaf, leaf_valid, put, read};
use crate::numbers::go_float;
use crate::sql;

/// The modes of a window, the first the default.
pub const WINDOW_MODES: [&str; 6] = ["git", "automations", "ade", "studio", "api", "docker"];

/// 0 leaves the list its own width.
fn ade_width(v: f64) -> bool {
    v == 0.0 || (340.0..=4000.0).contains(&v)
}

/// 0 is the default.
fn ade_side_width(v: f64) -> bool {
    v == 0.0 || (300.0..=480.0).contains(&v)
}

fn cell_editor_height(v: f64) -> bool {
    (120.0..=480.0).contains(&v)
}

fn width_key(mode: &str) -> String {
    format!("modes.{mode}.project.width")
}

fn width_user_set_key(mode: &str) -> String {
    format!("modes.{mode}.project.widthUserSet")
}

fn height_key(mode: &str) -> String {
    format!("modes.{mode}.operations.height")
}

fn defaults() -> model::Layout {
    let sizes = model::PanelSizes {
        project: model::ProjectSize {
            width: 260.0,
            width_user_set: false,
        },
        operations: model::OperationsSize { height: 200.0 },
    };
    model::Layout {
        panel: model::LayoutPanel {
            project: model::PanelProject { visible: true },
            ade: model::PanelAde {
                width: 0.0,
                side_open: true,
                side_width: 0.0,
            },
            cell_editor: model::PanelCellEditor { height: 180.0 },
        },
        modes: WINDOW_MODES
            .iter()
            .map(|mode| ((*mode).to_owned(), sizes.clone()))
            .collect::<BTreeMap<_, _>>(),
    }
}

fn decode(rows: &Leaves) -> model::Layout {
    let mut layout = defaults();
    leaf(
        rows,
        "panel.project.visible",
        &mut layout.panel.project.visible,
    );
    for (mode, sizes) in &mut layout.modes {
        leaf(rows, &width_key(mode), &mut sizes.project.width);
        leaf(
            rows,
            &width_user_set_key(mode),
            &mut sizes.project.width_user_set,
        );
        leaf(rows, &height_key(mode), &mut sizes.operations.height);
    }
    let ade = &mut layout.panel.ade;
    leaf_valid(rows, "panel.ade.width", &mut ade.width, |v| ade_width(*v));
    leaf(rows, "panel.ade.sideOpen", &mut ade.side_open);
    leaf_valid(rows, "panel.ade.sideWidth", &mut ade.side_width, |v| {
        ade_side_width(*v)
    });
    leaf_valid(
        rows,
        "panel.cellEditor.height",
        &mut layout.panel.cell_editor.height,
        |v| cell_editor_height(*v),
    );
    layout
}

/// A mode outside the app's own is skipped; [`check`] refuses those up front.
fn merge(layout: &mut model::Layout, patch: &model::LayoutPatch) {
    for (mode, sizes_patch) in &patch.modes {
        let Some(sizes) = layout.modes.get_mut(mode) else {
            continue;
        };
        if let Some(project) = &sizes_patch.project {
            if let Some(width) = project.width {
                sizes.project.width = width;
            }
            if let Some(set) = project.width_user_set {
                sizes.project.width_user_set = set;
            }
        }
        if let Some(height) = sizes_patch.operations.as_ref().and_then(|o| o.height) {
            sizes.operations.height = height;
        }
    }
    let Some(panel) = &patch.panel else {
        return;
    };
    if let Some(visible) = panel.project.as_ref().and_then(|p| p.visible) {
        layout.panel.project.visible = visible;
    }
    if let Some(ade) = &panel.ade {
        let merged = &mut layout.panel.ade;
        merged.width = ade.width.unwrap_or(merged.width);
        merged.side_open = ade.side_open.unwrap_or(merged.side_open);
        merged.side_width = ade.side_width.unwrap_or(merged.side_width);
    }
    if let Some(height) = panel.cell_editor.as_ref().and_then(|c| c.height) {
        layout.panel.cell_editor.height = height;
    }
}

pub(crate) fn check(patch: &model::LayoutPatch) -> Result<(), ServiceError> {
    let panel = patch.panel.as_ref();
    let ade = panel.and_then(|p| p.ade.as_ref());
    let refused = |name: &str, v: f64| {
        ServiceError::contract(format!("layout: {name}: invalid value {}", go_float(v)))
    };
    if let Some(v) = ade.and_then(|a| a.width).filter(|v| !ade_width(*v)) {
        return Err(refused("panel.ade.width", v));
    }
    if let Some(v) = ade
        .and_then(|a| a.side_width)
        .filter(|v| !ade_side_width(*v))
    {
        return Err(refused("panel.ade.sideWidth", v));
    }
    let height = panel
        .and_then(|p| p.cell_editor.as_ref())
        .and_then(|c| c.height);
    if let Some(v) = height.filter(|v| !cell_editor_height(*v)) {
        return Err(refused("panel.cellEditor.height", v));
    }
    let unknown = patch
        .modes
        .keys()
        .find(|m| !WINDOW_MODES.contains(&m.as_str()));
    match unknown {
        Some(mode) => Err(ServiceError::contract(format!(
            "layout: modes: unknown mode {mode:?}"
        ))),
        None => Ok(()),
    }
}

pub(crate) fn get(conn: &Connection) -> Result<model::Layout, ServiceError> {
    Ok(decode(&read(conn, sql::LAYOUT_ALL)?))
}

fn write(conn: &Connection, key: &str, value: &impl Serialize) -> Result<(), ServiceError> {
    put(conn, sql::LAYOUT_PUT, key, value)
}

/// Reads, merges and writes every leaf, inside the caller's transaction.
pub(crate) fn set(
    conn: &Connection,
    patch: &model::LayoutPatch,
) -> Result<model::Layout, ServiceError> {
    let mut layout = get(conn)?;
    merge(&mut layout, patch);
    let panel = &layout.panel;
    write(conn, "panel.project.visible", &panel.project.visible)?;
    write(conn, "panel.ade.width", &panel.ade.width)?;
    write(conn, "panel.ade.sideOpen", &panel.ade.side_open)?;
    write(conn, "panel.ade.sideWidth", &panel.ade.side_width)?;
    write(conn, "panel.cellEditor.height", &panel.cell_editor.height)?;
    for (mode, sizes) in &layout.modes {
        write(conn, &width_key(mode), &sizes.project.width)?;
        write(
            conn,
            &width_user_set_key(mode),
            &sizes.project.width_user_set,
        )?;
        write(conn, &height_key(mode), &sizes.operations.height)?;
    }
    Ok(layout)
}

#[cfg(test)]
mod tests {
    use kira_svc_store::steps::KIRA;
    use kira_svc_store::testkit::fresh;

    use super::*;

    #[test]
    fn a_patch_keeps_the_other_leaves() {
        let conn = fresh(KIRA).unwrap();
        let patch = |text: &str| serde_json::from_str::<model::LayoutPatch>(text).unwrap();
        set(
            &conn,
            &patch(r#"{"modes":{"ade":{"project":{"width":300}}}}"#),
        )
        .unwrap();
        let after = set(
            &conn,
            &patch(r#"{"panel":{"ade":{"sideOpen":false}},"modes":{"gone":{}}}"#),
        )
        .unwrap();
        assert_eq!(after, get(&conn).unwrap());
        assert_eq!(after.modes["ade"].project.width, 300.0);
        assert_eq!(after.modes["git"].project.width, 260.0);
        assert!(!after.panel.ade.side_open);
        assert!(!after.modes.contains_key("gone"));
    }
}
