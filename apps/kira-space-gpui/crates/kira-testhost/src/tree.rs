//! The mark tree of a drawn frame as JSON, numbered in paint order.

use std::collections::BTreeMap;

use gpui::{Bounds, FocusHandle, Hitbox, Hsla, Pixels, Quad, Role, Toggled, Window};
use harness::hook::{hex, round2};
use kira_ui::mark::record::{Child, Node, TextNode};
use serde_json::{Map, Value, json};

/// What `hit` asks about a node of the last tree.
pub(crate) enum Target {
    /// Hovered as GPUI's own hit test says, occlusion and content mask included.
    Marked(Hitbox, Option<FocusHandle>),
    /// A harness hook mark, which has no hitbox: the point is inside what shows of it.
    Legacy(Option<Bounds<Pixels>>),
    Root,
}

pub(crate) struct Tree {
    pub(crate) root: Value,
    /// By node number.
    pub(crate) targets: Vec<Target>,
}

pub(crate) fn rect(bounds: Bounds<Pixels>) -> Value {
    json!({
        "x": round2(bounds.origin.x.into()),
        "y": round2(bounds.origin.y.into()),
        "w": round2(bounds.size.width.into()),
        "h": round2(bounds.size.height.into()),
    })
}

/// The ARIA name of a role, as far as the two differ.
fn role_name(role: Role) -> Option<String> {
    Some(match role {
        Role::GenericContainer => return None,
        Role::TextInput | Role::MultilineTextInput => "textbox".into(),
        Role::CheckBox => "checkbox".into(),
        Role::ComboBox => "combobox".into(),
        Role::ListBoxOption | Role::MenuListOption => "option".into(),
        Role::Cell => "cell".into(),
        Role::GridCell => "gridcell".into(),
        Role::Image => "img".into(),
        Role::RadioButton => "radio".into(),
        Role::Splitter => "separator".into(),
        other => format!("{other:?}").to_lowercase(),
    })
}

/// The widest border a strip is taken for, logical px.
const STRIP: f32 = 4.0;

/// What was painted exactly on a box.
#[derive(Default)]
struct Painted {
    fill: Option<Hsla>,
    /// The border's colour, whichever side it is on.
    border: Option<Hsla>,
    /// Each side with a border: width in logical px and colour.
    sides: BTreeMap<&'static str, (f32, Hsla)>,
    /// Top left, top right, bottom right, bottom left, in logical px.
    radius: [f32; 4],
}

/// Quads painted exactly on a box: the element's own fill and border.
struct Paint {
    quads: Vec<Quad>,
    scale: f32,
}

impl Paint {
    /// The topmost fill and border on `bounds`.
    fn on(&self, bounds: Bounds<Pixels>) -> Painted {
        let near =
            |scaled: f32, logical: Pixels| (scaled / self.scale - f32::from(logical)).abs() < 1.0;
        let mut painted = Painted::default();
        let mut fill_order = 0;
        let mut border_order = 0;
        for quad in &self.quads {
            let b = quad.bounds;
            if !(near(b.origin.x.0, bounds.origin.x)
                && near(b.origin.y.0, bounds.origin.y)
                && near(b.size.width.0, bounds.size.width)
                && near(b.size.height.0, bounds.size.height))
            {
                continue;
            }
            let c = quad.corner_radii;
            let radius = [
                c.top_left.0,
                c.top_right.0,
                c.bottom_right.0,
                c.bottom_left.0,
            ]
            .map(|r| r / self.scale);
            // GPUI paints a square border as the quad masked to thin strips, filled with the
            // border's colour.
            let shown = b.intersect(&quad.content_mask.bounds);
            let thin = |shown: f32, whole: f32| shown < whole && shown <= STRIP * self.scale;
            let strip = thin(shown.size.width.0, b.size.width.0)
                || thin(shown.size.height.0, b.size.height.0);
            if let Some(color) = quad.background.as_solid().filter(|c| c.a > 0.0) {
                if strip {
                    if border_order <= quad.order {
                        border_order = quad.order;
                        painted.border = Some(color);
                    }
                    // GPUI draws a short rounded fill in strips too.
                    if radius.iter().any(|corner| *corner > 0.0) {
                        painted.radius = radius;
                    }
                    let (side, width) = if shown.size.height.0 < b.size.height.0 {
                        let top = (shown.origin.y.0 - b.origin.y.0).abs() < 1.0;
                        (if top { "top" } else { "bottom" }, shown.size.height.0)
                    } else {
                        let left = (shown.origin.x.0 - b.origin.x.0).abs() < 1.0;
                        (if left { "left" } else { "right" }, shown.size.width.0)
                    };
                    painted.sides.insert(side, (width / self.scale, color));
                } else if fill_order <= quad.order {
                    fill_order = quad.order;
                    painted.fill = Some(color);
                    painted.radius = radius;
                }
            }
            let w = quad.border_widths;
            let edges = [
                ("top", w.top.0),
                ("right", w.right.0),
                ("bottom", w.bottom.0),
                ("left", w.left.0),
            ];
            if quad.border_color.a > 0.0 && edges.iter().any(|(_, width)| *width > 0.0) {
                if border_order <= quad.order {
                    border_order = quad.order;
                    painted.border = Some(quad.border_color);
                }
                painted.radius = radius;
                for (side, width) in edges.into_iter().filter(|(_, width)| *width > 0.0) {
                    painted
                        .sides
                        .insert(side, (width / self.scale, quad.border_color));
                }
            }
        }
        // GPUI draws a narrow rounded fill as a top and a bottom border that all but meet.
        if painted.fill.is_none()
            && f32::from(bounds.size.width) <= STRIP
            && let (Some((top, _)), Some((bottom, colour))) =
                (painted.sides.get("top"), painted.sides.get("bottom"))
            && top + bottom >= f32::from(bounds.size.height) - STRIP
        {
            painted.fill = Some(*colour);
            painted.border = None;
            painted.sides.clear();
        }
        painted
    }
}

struct Build {
    paint: Paint,
    targets: Vec<Target>,
}

impl Build {
    fn next(&mut self, target: Target) -> usize {
        self.targets.push(target);
        self.targets.len() - 1
    }

    fn child(&mut self, child: &Child) -> Value {
        match child {
            Child::Node(node) => self.node(node),
            Child::Text(text) => text_json(text),
        }
    }

    fn node(&mut self, node: &Node) -> Value {
        let n = self.next(Target::Marked(node.hitbox.clone(), node.focus.clone()));
        let mut out = Map::new();
        out.insert("n".into(), n.into());
        out.insert("testid".into(), node.testid.as_str().into());
        let attrs: Map<String, Value> = node
            .data
            .iter()
            .map(|(name, value)| (format!("data-{name}"), value.as_str().into()))
            .collect();
        out.insert("attrs".into(), attrs.into());
        let mut put = |key: &str, value: Option<Value>| {
            if let Some(value) = value {
                out.insert(key.into(), value);
            }
        };
        put("role", node.role.and_then(role_name).map(Value::from));
        put("label", node.label.clone().map(Value::from));
        put("value", node.value.clone().map(Value::from));
        put("placeholder", node.placeholder.clone().map(Value::from));
        put("selected", node.selected.map(Value::from));
        put("expanded", node.expanded.map(Value::from));
        put(
            "checked",
            node.checked.map(|toggled| {
                Value::from(match toggled {
                    Toggled::True => "true",
                    Toggled::False => "false",
                    Toggled::Mixed => "mixed",
                })
            }),
        );
        put("disabled", node.disabled.then_some(Value::Bool(true)));
        put("focused", node.focused.then_some(Value::Bool(true)));
        put(
            "opacity",
            (node.opacity < 1.0).then(|| Value::from(round2(node.opacity))),
        );
        let painted = self.paint.on(node.bounds);
        put("background", painted.fill.map(|c| hex(c).into()));
        put("border", painted.border.map(|c| hex(c).into()));
        put(
            "borders",
            (!painted.sides.is_empty()).then(|| {
                painted
                    .sides
                    .iter()
                    .map(|(side, (width, color))| {
                        let edge = json!({ "width": round2(*width), "color": hex(*color) });
                        ((*side).to_owned(), edge)
                    })
                    .collect::<Map<String, Value>>()
                    .into()
            }),
        );
        put("radius", radius_json(painted.radius));
        put("ink", node.ink.map(|c| hex(c).into()));
        put("level", node.level.map(Value::from));
        put(
            "scroll",
            node.scroll.map(|s| {
                json!({
                    "left": round2(s.left.into()),
                    "top": round2(s.top.into()),
                    "width": round2(s.width.into()),
                    "height": round2(s.height.into()),
                })
            }),
        );
        out.insert("box".into(), rect(node.bounds));
        out.insert("clip".into(), node.clip.map_or(Value::Null, rect));
        let children: Vec<Value> = node.children.iter().map(|c| self.child(c)).collect();
        out.insert("children".into(), children.into());
        Value::Object(out)
    }
}

/// One number when the four corners agree; absent for a square box.
fn radius_json(radius: [f32; 4]) -> Option<Value> {
    if radius.iter().all(|r| *r <= 0.0) {
        return None;
    }
    let [first, ..] = radius;
    Some(if radius.iter().all(|r| (r - first).abs() < 0.01) {
        round2(first).into()
    } else {
        radius.map(round2).to_vec().into()
    })
}

/// `start` and `end` count UTF-16 units, as a JavaScript string does.
fn text_json(text: &TextNode) -> Value {
    let units = |byte: usize| {
        text.text
            .get(..byte)
            .map_or(0, |head| head.encode_utf16().count())
    };
    let runs: Vec<Value> = text
        .runs
        .iter()
        .map(|(range, color)| {
            json!({ "start": units(range.start), "end": units(range.end), "color": hex(*color) })
        })
        .collect();
    let mut out = json!({
        "text": text.text,
        "box": rect(text.bounds),
        "clip": text.clip.map_or(Value::Null, rect),
        "runs": runs,
        "truncated": text.truncated,
    });
    if text.echo {
        out["echo"] = true.into();
    }
    if let Some(font) = &text.font {
        out["font"] = json!({
            "size": round2(font.size.into()),
            "weight": round2(font.weight),
            "family": font.family.as_ref(),
        });
    }
    if let Some((x, w)) = text.ink {
        out["ink"] = json!({ "x": round2(x.into()), "w": round2(w.into()) });
    }
    out
}

/// The root covers the window; `legacy` adds the subtrees a harness hook view marked.
pub(crate) fn build(
    children: &[Child],
    window: &Window,
    legacy: impl FnOnce(&mut Vec<Target>) -> Vec<Value>,
) -> Tree {
    let mut build = Build {
        paint: Paint {
            quads: window.painted_quads(),
            scale: window.scale_factor(),
        },
        targets: Vec::new(),
    };
    let n = build.next(Target::Root);
    let mut kids: Vec<Value> = children.iter().map(|c| build.child(c)).collect();
    kids.extend(legacy(&mut build.targets));
    let view = Bounds {
        origin: gpui::Point::default(),
        size: window.viewport_size(),
    };
    Tree {
        root: json!({ "n": n, "box": rect(view), "clip": rect(view), "children": kids }),
        targets: build.targets,
    }
}
