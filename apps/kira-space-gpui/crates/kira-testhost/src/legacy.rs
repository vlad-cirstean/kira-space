//! The harness hook's marks of the `grid` example, as the tree the web grid has: the data grid,
//! its header cells and viewport, rows, cells. `examples/grid` keeps these marks until its crate
//! replaces it.

use std::collections::BTreeMap;

use gpui::{Bounds, Pixels, point, px, size};
use serde_json::{Map, Value, json};

use crate::tree::{Target, rect};

struct Mark {
    id: String,
    bounds: Bounds<Pixels>,
    info: Value,
}

fn bounds(x: f64, y: f64, w: f64, h: f64) -> Bounds<Pixels> {
    Bounds {
        origin: point(px(x as f32), px(y as f32)),
        size: size(px(w as f32), px(h as f32)),
    }
}

fn marks(list: &Value) -> Vec<Mark> {
    list.as_array()
        .into_iter()
        .flatten()
        .map(|info| {
            let at = |key: &str| info[key].as_f64().unwrap_or(0.0);
            Mark {
                id: info["id"].as_str().unwrap_or_default().to_owned(),
                bounds: bounds(at("x"), at("y"), at("w"), at("h")),
                info: info.clone(),
            }
        })
        .collect()
}

struct Build<'a> {
    targets: &'a mut Vec<Target>,
    texts: BTreeMap<String, Value>,
}

impl Build<'_> {
    fn node(
        &mut self,
        testid: &str,
        attrs: Map<String, Value>,
        bounds: Bounds<Pixels>,
        clip: Bounds<Pixels>,
        children: impl FnOnce(&mut Self) -> Vec<Value>,
    ) -> Map<String, Value> {
        let shown = clip.intersect(&bounds);
        let shown = (!shown.is_empty()).then_some(shown);
        let n = self.targets.len();
        self.targets.push(Target::Legacy(shown));
        let children = children(self);
        let mut out = Map::new();
        out.insert("n".into(), n.into());
        out.insert("testid".into(), testid.into());
        out.insert("attrs".into(), attrs.into());
        out.insert("box".into(), rect(bounds));
        out.insert("clip".into(), shown.map_or(Value::Null, rect));
        out.insert("children".into(), children.into());
        out
    }

    /// The text and badge marked inside a node, else the text the node's own mark states.
    fn texts_of(&self, mark: &Mark, clip: Bounds<Pixels>) -> Vec<Value> {
        let inner: Vec<&Value> = ["text", "badge"]
            .iter()
            .filter_map(|part| self.texts.get(&format!("{}/{part}", mark.id)))
            .collect();
        let stated = if inner.is_empty() {
            vec![&mark.info]
        } else {
            inner
        };
        stated
            .into_iter()
            .filter_map(|info| {
                let text = info["text"].as_str().filter(|text| !text.is_empty())?;
                let at = |key: &str| info[key].as_f64().unwrap_or(0.0);
                let area = bounds(at("x"), at("y"), at("w"), at("h"));
                let shown = clip.intersect(&area);
                Some(json!({
                    "text": text,
                    "box": rect(area),
                    "clip": if shown.is_empty() { Value::Null } else { rect(shown) },
                    "runs": [{ "start": 0, "end": text.encode_utf16().count(), "color": info["color"] }],
                }))
            })
            .collect()
    }

    /// A marked cell with its texts, state and fill.
    fn cell(
        &mut self,
        testid: &str,
        attrs: Map<String, Value>,
        mark: &Mark,
        clip: Bounds<Pixels>,
    ) -> Value {
        let texts = self.texts_of(mark, clip);
        let mut out = self.node(testid, attrs, mark.bounds, clip, |_| texts);
        if mark.info["selected"] == true {
            out.insert("selected".into(), true.into());
        }
        if let Some(fill) = mark.info["background"].as_str() {
            out.insert("background".into(), fill.into());
        }
        Value::Object(out)
    }
}

fn attr(name: &str, value: &str) -> Map<String, Value> {
    Map::from_iter([(name.to_owned(), Value::from(value))])
}

/// The data grid subtree from the hook's node list; empty without a grid.
pub(crate) fn grid(list: &Value, targets: &mut Vec<Target>) -> Vec<Value> {
    let all = marks(list);
    let (texts, marked): (Vec<Mark>, Vec<Mark>) = all
        .into_iter()
        .partition(|m| m.id.ends_with("/text") || m.id.ends_with("/badge"));
    let Some(viewport) = marked.iter().find(|m| m.id == "grid-viewport") else {
        return Vec::new();
    };
    let number = |key: &str| {
        viewport.info["attrs"][key]
            .as_str()
            .and_then(|v| v.parse::<f64>().ok())
            .unwrap_or(0.0)
    };
    let body = bounds(number("x"), number("y"), number("width"), number("height"));
    let mut headers = Vec::new();
    let mut rows: BTreeMap<usize, Vec<(&str, &Mark)>> = BTreeMap::new();
    let mut gutter = body.origin.x;
    let mut others = Vec::new();
    for mark in &marked {
        match mark.id.split_once(':') {
            Some(("grid-header", column)) => headers.push((column, mark)),
            Some(("grid-gutter", row)) => {
                gutter = gutter.max(mark.bounds.right());
                if let Ok(row) = row.parse() {
                    rows.entry(row).or_default().insert(0, ("", mark));
                }
            }
            Some(("grid-cell", rest)) => {
                if let Some((row, column)) = rest.split_once(':')
                    && let Ok(row) = row.parse()
                {
                    rows.entry(row).or_default().push((column, mark));
                }
            }
            _ if mark.id != "grid-viewport" => others.push(mark),
            _ => {}
        }
    }
    headers.sort_by(|a, b| {
        a.1.bounds
            .origin
            .x
            .partial_cmp(&b.1.bounds.origin.x)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    // Header cells run past the viewport's sides; the grid does not.
    let top = headers
        .iter()
        .fold(body.origin.y, |top, (_, m)| top.min(m.bounds.origin.y));
    let whole = Bounds {
        origin: point(body.origin.x, top),
        size: size(body.size.width, body.bottom() - top),
    };
    // Cells scrolled under the pinned gutter do not show.
    let cells = Bounds {
        origin: point(gutter, body.origin.y),
        size: size((body.right() - gutter).max(px(0.0)), body.size.height),
    };
    let mut build = Build {
        targets,
        texts: texts.into_iter().map(|m| (m.id, m.info)).collect(),
    };
    let data_grid = build.node("data-grid", Map::new(), whole, whole, |build| {
        let mut kids: Vec<Value> = headers
            .iter()
            .map(|(column, mark)| {
                build.cell("grid-header-cell", attr("data-column", column), mark, whole)
            })
            .collect();
        let mut body_node = build.node("grid-viewport", Map::new(), body, body, |build| {
            rows.iter_mut()
                .map(|(row, row_cells)| {
                    row_cells.sort_by(|a, b| {
                        a.1.bounds
                            .origin
                            .x
                            .partial_cmp(&b.1.bounds.origin.x)
                            .unwrap_or(std::cmp::Ordering::Equal)
                    });
                    let span = row_cells
                        .iter()
                        .map(|(_, m)| m.bounds)
                        .reduce(|a, b| a.union(&b))
                        .unwrap_or_default();
                    let row = row.to_string();
                    let out = build.node("grid-row", attr("data-row", &row), span, body, |build| {
                        row_cells
                            .iter()
                            .map(|(column, mark)| {
                                if mark.id.starts_with("grid-gutter:") {
                                    build.cell("grid-gutter-cell", Map::new(), mark, body)
                                } else {
                                    let mut attrs = attr("data-column", column);
                                    if mark.info["attrs"]["active"] == "true" {
                                        attrs.insert("data-active".into(), "true".into());
                                    }
                                    build.cell("grid-cell", attrs, mark, cells)
                                }
                            })
                            .collect()
                    });
                    Value::Object(out)
                })
                .collect()
        });
        body_node.insert(
            "scroll".into(),
            json!({
                "left": number("scrollLeft"),
                "top": number("scrollTop"),
                "width": number("scrollWidth"),
                "height": number("scrollHeight"),
            }),
        );
        kids.push(Value::Object(body_node));
        kids
    });
    let mut out = vec![Value::Object(data_grid)];
    for mark in others {
        out.push(build.cell(&mark.id.clone(), Map::new(), mark, mark.bounds));
    }
    out
}
