//! The mark tree of a drawn frame as JSON, numbered in paint order.

use gpui::{Bounds, Hitbox, Hsla, Pixels, Quad, Rgba, Role, Toggled, Window};
use kira_ui::mark::record::{Child, Node, TextNode};
use serde_json::{Map, Value, json};

/// What `hit` asks about a node of the last tree.
pub(crate) enum Target {
    /// Hovered as GPUI's own hit test says, occlusion and content mask included.
    Marked(Hitbox),
    /// A harness hook mark, which has no hitbox: the point is inside what shows of it.
    Legacy(Option<Bounds<Pixels>>),
    Root,
}

pub(crate) struct Tree {
    pub(crate) root: Value,
    /// By node number.
    pub(crate) targets: Vec<Target>,
}

fn round2(value: f32) -> f64 {
    (f64::from(value) * 100.0).round() / 100.0
}

pub(crate) fn rect(bounds: Bounds<Pixels>) -> Value {
    json!({
        "x": round2(bounds.origin.x.into()),
        "y": round2(bounds.origin.y.into()),
        "w": round2(bounds.size.width.into()),
        "h": round2(bounds.size.height.into()),
    })
}

pub(crate) fn hex(color: impl Into<Rgba>) -> String {
    let color = color.into();
    let byte = |v: f32| (v * 255.0).round() as u8;
    let (r, g, b, a) = (byte(color.r), byte(color.g), byte(color.b), byte(color.a));
    if a == 255 {
        format!("#{r:02x}{g:02x}{b:02x}")
    } else {
        format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
    }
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
        other => format!("{other:?}").to_lowercase(),
    })
}

/// The widest border a strip is taken for, logical px.
const STRIP: f32 = 4.0;

/// Quads painted exactly on a box: the element's own fill and border.
struct Paint {
    quads: Vec<Quad>,
    scale: f32,
}

impl Paint {
    /// The topmost fill and border on `bounds`.
    fn on(&self, bounds: Bounds<Pixels>) -> (Option<Hsla>, Option<Hsla>) {
        let near =
            |scaled: f32, logical: Pixels| (scaled / self.scale - f32::from(logical)).abs() < 1.0;
        let mut fill: Option<(u32, Hsla)> = None;
        let mut border: Option<(u32, Hsla)> = None;
        for quad in &self.quads {
            let b = quad.bounds;
            if !(near(b.origin.x.0, bounds.origin.x)
                && near(b.origin.y.0, bounds.origin.y)
                && near(b.size.width.0, bounds.size.width)
                && near(b.size.height.0, bounds.size.height))
            {
                continue;
            }
            // GPUI paints a square border as the quad masked to thin strips, filled with the
            // border's colour.
            let shown = b.intersect(&quad.content_mask.bounds).size;
            let thin = |shown: f32, whole: f32| shown < whole && shown <= STRIP * self.scale;
            let strip =
                thin(shown.width.0, b.size.width.0) || thin(shown.height.0, b.size.height.0);
            if let Some(color) = quad.background.as_solid().filter(|c| c.a > 0.0) {
                let slot = if strip { &mut border } else { &mut fill };
                if slot.is_none_or(|(order, _)| order <= quad.order) {
                    *slot = Some((quad.order, color));
                }
            }
            let w = quad.border_widths;
            let edged = [w.top.0, w.right.0, w.bottom.0, w.left.0]
                .iter()
                .any(|width| *width > 0.0);
            if edged
                && quad.border_color.a > 0.0
                && border.is_none_or(|(order, _)| order <= quad.order)
            {
                border = Some((quad.order, quad.border_color));
            }
        }
        (fill.map(|f| f.1), border.map(|b| b.1))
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
        let n = self.next(Target::Marked(node.hitbox.clone()));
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
        let (fill, border) = self.paint.on(node.bounds);
        put("background", fill.map(|c| hex(c).into()));
        put("border", border.map(|c| hex(c).into()));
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
    json!({
        "text": text.text,
        "box": rect(text.bounds),
        "clip": text.clip.map_or(Value::Null, rect),
        "runs": runs,
    })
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
