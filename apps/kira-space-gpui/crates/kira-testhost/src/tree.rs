//! The mark tree of a drawn frame as JSON, numbered in paint order.

use std::collections::{BTreeMap, HashMap};

use gpui::{
    Bounds, FocusHandle, Hitbox, Hsla, Pixels, Quad, Role, ScaledPixels, SharedString, TextAlign,
    Toggled, Window,
};
use harness::hook::{hex, round2};
use kira_ui::mark::record::{self, Child, Node, TextNode};
use serde::Serialize;
use serde::ser::{SerializeMap as _, Serializer};
use serde_json::value::{RawValue, to_raw_value};

/// What `hit` asks about a node of the last tree.
pub(crate) enum Target {
    /// Hovered as GPUI's own hit test says, occlusion and content mask included.
    Marked(Hitbox, Option<FocusHandle>),
    Root,
}

pub(crate) struct Tree {
    /// Written once: replies carry it and the next one is compared with it.
    pub(crate) root: Box<RawValue>,
    /// By node number.
    pub(crate) targets: Vec<Target>,
}

#[derive(Serialize)]
struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

fn rect(bounds: Bounds<Pixels>) -> Rect {
    Rect {
        x: round2(bounds.origin.x.into()),
        y: round2(bounds.origin.y.into()),
        w: round2(bounds.size.width.into()),
        h: round2(bounds.size.height.into()),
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
    /// Quads by the whole logical pixel their origin is in, each list in paint order.
    at: HashMap<(i32, i32), Vec<usize>>,
}

/// Which edge of `whole` a masked part `shown` of it lies on: the thinner axis decides.
fn edge(shown: Bounds<ScaledPixels>, whole: Bounds<ScaledPixels>) -> (&'static str, f32) {
    if shown.size.height.0 <= shown.size.width.0 {
        let top = (shown.origin.y.0 - whole.origin.y.0).abs() < 1.0;
        (if top { "top" } else { "bottom" }, shown.size.height.0)
    } else {
        let left = (shown.origin.x.0 - whole.origin.x.0).abs() < 1.0;
        (if left { "left" } else { "right" }, shown.size.width.0)
    }
}

fn solid(quad: &Quad) -> Option<Hsla> {
    quad.background.as_solid().filter(|c| c.a > 0.0)
}

fn radii(quad: &Quad) -> [f32; 4] {
    let c = quad.corner_radii;
    [
        c.top_left.0,
        c.top_right.0,
        c.bottom_right.0,
        c.bottom_left.0,
    ]
}

fn cell(x: f32, y: f32) -> (i32, i32) {
    (x.floor() as i32, y.floor() as i32)
}

impl Paint {
    fn new(quads: Vec<Quad>, scale: f32) -> Self {
        let mut at: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
        for (index, quad) in quads.iter().enumerate() {
            let origin = quad.bounds.origin;
            let key = cell(origin.x.0 / scale, origin.y.0 / scale);
            at.entry(key).or_default().push(index);
        }
        Self { quads, scale, at }
    }

    /// The quads painted on `bounds`, in paint order. An origin less than a pixel away is at
    /// most one cell away.
    fn here(&self, bounds: Bounds<Pixels>) -> Vec<&Quad> {
        let (x, y) = cell(bounds.origin.x.into(), bounds.origin.y.into());
        let mut found: Vec<usize> = (-1..=1)
            .flat_map(|dx| (-1..=1).map(move |dy| (x.saturating_add(dx), y.saturating_add(dy))))
            .filter_map(|key| self.at.get(&key))
            .flatten()
            .copied()
            .filter(|&index| self.exactly(&self.quads[index], bounds))
            .collect();
        found.sort_unstable();
        found.into_iter().map(|index| &self.quads[index]).collect()
    }

    /// Whether `quad` was painted exactly on `bounds`.
    fn exactly(&self, quad: &Quad, bounds: Bounds<Pixels>) -> bool {
        let near =
            |scaled: f32, logical: Pixels| (scaled / self.scale - f32::from(logical)).abs() < 1.0;
        let b = quad.bounds;
        near(b.origin.x.0, bounds.origin.x)
            && near(b.origin.y.0, bounds.origin.y)
            && near(b.size.width.0, bounds.size.width)
            && near(b.size.height.0, bounds.size.height)
    }

    /// The topmost fill and border on `bounds`.
    fn on(&self, bounds: Bounds<Pixels>) -> Painted {
        let mut painted = Painted::default();
        let mut fill_order = 0;
        let mut border_order = 0;
        let here = self.here(bounds);
        // GPUI paints a rounded fill as bands: the whole quad masked to each edge, and a square
        // one of the same colour masked to the interior.
        let rounded: Vec<Hsla> = here
            .iter()
            .filter(|q| radii(q).iter().any(|r| *r > 0.0))
            .filter_map(|q| solid(q))
            .collect();
        for quad in here {
            let b = quad.bounds;
            let radius = radii(quad).map(|r| r / self.scale);
            let square = radius.iter().all(|r| *r <= 0.0);
            // GPUI paints a square border as the quad masked to thin strips, filled with the
            // border's colour.
            let shown = b.intersect(&quad.content_mask.bounds);
            let thin = |shown: f32, whole: f32| shown < whole && shown <= STRIP * self.scale;
            let strip = thin(shown.size.width.0, b.size.width.0)
                || thin(shown.size.height.0, b.size.height.0);
            let interior =
                square && shown != b && solid(quad).is_some_and(|c| rounded.contains(&c));
            if let Some(color) = solid(quad).filter(|_| !interior) {
                if square && strip {
                    if border_order <= quad.order {
                        border_order = quad.order;
                        painted.border = Some(color);
                    }
                    let (side, width) = edge(shown, b);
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
        painted
    }

    /// The colour painted behind `bounds`: the topmost opaque fill that covers them and is not
    /// their own. `whole` takes one of their own size too, for the window.
    fn under(&self, bounds: Bounds<Pixels>, whole: bool) -> Option<Hsla> {
        let px = |v: Pixels| f32::from(v) * self.scale;
        self.quads
            .iter()
            .filter(|q| whole || !self.exactly(q, bounds))
            .filter(|q| {
                let shown = q.bounds.intersect(&q.content_mask.bounds);
                shown.origin.x.0 <= px(bounds.origin.x) + 1.0
                    && shown.origin.y.0 <= px(bounds.origin.y) + 1.0
                    && shown.origin.x.0 + shown.size.width.0 >= px(bounds.right()) - 1.0
                    && shown.origin.y.0 + shown.size.height.0 >= px(bounds.bottom()) - 1.0
            })
            .filter_map(|q| Some((q.order, solid(q).filter(|c| c.a >= 1.0)?)))
            .max_by_key(|(order, _)| *order)
            .map(|(_, colour)| colour)
    }
}

/// `data-ground` of a mark that paints no fill of its own.
const GROUND: &str = "ground";

/// The field order is the one specs and dumps have always read.
#[derive(Serialize)]
struct NodeOut<'a> {
    n: usize,
    testid: &'a str,
    attrs: Attrs<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    role: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    label: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    value: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    placeholder: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    selected: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    expanded: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    checked: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    disabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    focused: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    hidden: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    opacity: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    background: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    border: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    borders: Option<BTreeMap<&'static str, SideOut>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    radius: Option<Radius>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ink: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    under: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    clear: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    level: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    scroll: Option<ScrollOut>,
    #[serde(rename = "box")]
    bounds: Rect,
    clip: Option<Rect>,
    children: Vec<ChildOut<'a>>,
}

/// `data-*`, a repeated name keeping its first place and its last value.
struct Attrs<'a>(&'a [(SharedString, SharedString)]);

impl Serialize for Attrs<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        for (at, (name, value)) in self.0.iter().enumerate() {
            if self.0[..at].iter().any(|(earlier, _)| earlier == name) {
                continue;
            }
            let last = self.0.iter().rev().find(|(later, _)| later == name);
            let value = last.map_or(value, |(_, value)| value);
            map.serialize_entry(&format_args!("data-{name}"), value.as_ref())?;
        }
        map.end()
    }
}

#[derive(Serialize)]
struct SideOut {
    width: f64,
    color: String,
}

#[derive(Serialize)]
#[serde(untagged)]
enum Radius {
    All(f64),
    Each([f64; 4]),
}

#[derive(Serialize)]
struct ScrollOut {
    left: f64,
    top: f64,
    width: f64,
    height: f64,
}

#[derive(Serialize)]
#[serde(untagged)]
enum ChildOut<'a> {
    Node(Box<NodeOut<'a>>),
    Text(Box<TextOut<'a>>),
}

#[derive(Serialize)]
struct RunOut {
    start: usize,
    end: usize,
    color: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    weight: Option<f64>,
}

#[derive(Serialize)]
struct FontOut<'a> {
    size: f64,
    weight: f64,
    family: &'a str,
}

#[derive(Serialize)]
struct InkOut {
    x: f64,
    w: f64,
}

#[derive(Serialize)]
struct TextOut<'a> {
    text: &'a str,
    #[serde(rename = "box")]
    bounds: Rect,
    clip: Option<Rect>,
    runs: Vec<RunOut>,
    truncated: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    shown: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    echo: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    field: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    font: Option<FontOut<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    align: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ink: Option<InkOut>,
}

#[derive(Serialize)]
struct RootOut<'a> {
    n: usize,
    #[serde(rename = "box")]
    bounds: Rect,
    clip: Rect,
    children: Vec<ChildOut<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    background: Option<String>,
}

struct Build {
    paint: Paint,
    /// A look run also asks what is behind each node, and which are drawn clear.
    look: bool,
    clear: Vec<Bounds<Pixels>>,
    targets: Vec<Target>,
}

impl Build {
    fn next(&mut self, target: Target) -> usize {
        self.targets.push(target);
        self.targets.len() - 1
    }

    fn child<'a>(&mut self, child: &'a Child) -> ChildOut<'a> {
        match child {
            Child::Node(node) => ChildOut::Node(Box::new(self.node(node))),
            Child::Text(text) => ChildOut::Text(Box::new(text_out(text))),
        }
    }

    fn node<'a>(&mut self, node: &'a Node) -> NodeOut<'a> {
        let n = self.next(Target::Marked(node.hitbox.clone(), node.focus.clone()));
        let painted = self.paint.on(node.bounds);
        // A fill on exactly this box may be an ancestor's on the same box.
        let ground = |(name, value): &(SharedString, SharedString)| {
            name.as_ref() == GROUND && value.as_ref() == "parent"
        };
        let own_fill = painted.fill.filter(|_| !node.data.iter().any(ground));
        let borders = (!painted.sides.is_empty()).then(|| {
            painted
                .sides
                .iter()
                .map(|(side, (width, color))| {
                    let edge = SideOut {
                        width: round2(*width),
                        color: hex(*color),
                    };
                    (*side, edge)
                })
                .collect()
        });
        let under = self
            .look
            .then(|| self.paint.under(node.bounds, false))
            .flatten();
        let clear = self.look
            && self
                .clear
                .iter()
                .any(|area| area.intersect(&node.bounds) == node.bounds);
        let role = node.role.and_then(role_name);
        NodeOut {
            n,
            testid: node.testid.as_str(),
            attrs: Attrs(&node.data),
            role,
            label: node.label.as_deref(),
            value: node.value.as_deref(),
            placeholder: node.placeholder.as_deref(),
            selected: node.selected,
            expanded: node.expanded,
            checked: node.checked.map(|toggled| match toggled {
                Toggled::True => "true",
                Toggled::False => "false",
                Toggled::Mixed => "mixed",
            }),
            disabled: node.disabled.then_some(true),
            focused: node.focused.then_some(true),
            hidden: node.hidden.then_some(true),
            opacity: (node.opacity < 1.0).then(|| round2(node.opacity)),
            background: own_fill.map(hex),
            border: painted.border.map(hex),
            borders,
            radius: radius_out(painted.radius),
            ink: node.ink.map(hex),
            under: under.map(hex),
            clear: clear.then_some(true),
            level: node.level,
            scroll: node.scroll.map(|s| ScrollOut {
                left: round2(s.left.into()),
                top: round2(s.top.into()),
                width: round2(s.width.into()),
                height: round2(s.height.into()),
            }),
            bounds: rect(node.bounds),
            clip: node.clip.map(rect),
            children: node.children.iter().map(|c| self.child(c)).collect(),
        }
    }
}

/// One number when the four corners agree; absent for a square box.
fn radius_out(radius: [f32; 4]) -> Option<Radius> {
    if radius.iter().all(|r| *r <= 0.0) {
        return None;
    }
    let [first, ..] = radius;
    Some(if radius.iter().all(|r| (r - first).abs() < 0.01) {
        Radius::All(round2(first))
    } else {
        Radius::Each(radius.map(round2))
    })
}

/// `start` and `end` count UTF-16 units, as a JavaScript string does.
fn text_out(text: &TextNode) -> TextOut<'_> {
    let units = |byte: usize| {
        text.text
            .get(..byte)
            .map_or(0, |head| head.encode_utf16().count())
    };
    let runs = text
        .runs
        .iter()
        .map(|(range, color, weight)| RunOut {
            start: units(range.start),
            end: units(range.end),
            color: hex(*color),
            weight: weight.map(round2),
        })
        .collect();
    TextOut {
        text: &text.text,
        bounds: rect(text.bounds),
        clip: text.clip.map(rect),
        runs,
        truncated: text.truncated,
        shown: text.shown.as_deref(),
        echo: text.echo.then_some(true),
        field: text.field.then_some(true),
        font: text.font.as_ref().map(|font| FontOut {
            size: round2(font.size.into()),
            weight: round2(font.weight),
            family: font.family.as_ref(),
        }),
        align: match text.align {
            TextAlign::Left => None,
            TextAlign::Center => Some("center"),
            TextAlign::Right => Some("right"),
        },
        ink: text.ink.map(|(x, w)| InkOut {
            x: round2(x.into()),
            w: round2(w.into()),
        }),
    }
}

/// The root covers the window.
pub(crate) fn build(children: &[Child], window: &Window) -> serde_json::Result<Tree> {
    let mut build = Build {
        paint: Paint::new(window.painted_quads(), window.scale_factor()),
        look: std::env::var_os("KIRA_LOOK").is_some(),
        clear: record::clear_areas(),
        targets: Vec::new(),
    };
    let n = build.next(Target::Root);
    let kids = children.iter().map(|c| build.child(c)).collect();
    let view = Bounds {
        origin: gpui::Point::default(),
        size: window.viewport_size(),
    };
    let background = build
        .look
        .then(|| build.paint.under(view, true))
        .flatten()
        .map(hex);
    let root = to_raw_value(&RootOut {
        n,
        bounds: rect(view),
        clip: rect(view),
        children: kids,
        background,
    })?;
    Ok(Tree {
        root,
        targets: build.targets,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{
        BorderStyle, ContentMask, Corners, Edges, point, px, size, solid_background,
        transparent_black,
    };

    fn area(x: f32, y: f32, w: f32, h: f32) -> Bounds<ScaledPixels> {
        Bounds {
            origin: point(ScaledPixels(x), ScaledPixels(y)),
            size: size(ScaledPixels(w), ScaledPixels(h)),
        }
    }

    fn quad(radius: f32, mask: Bounds<ScaledPixels>, fill: Hsla) -> Quad {
        Quad {
            order: 1,
            border_style: BorderStyle::default(),
            bounds: area(0.0, 0.0, 110.0, 36.0),
            content_mask: ContentMask { bounds: mask },
            background: solid_background(fill),
            border_color: transparent_black(),
            corner_radii: Corners::all(ScaledPixels(radius)),
            border_widths: Edges::default(),
        }
    }

    fn painted(quads: Vec<Quad>) -> Painted {
        let paint = Paint::new(quads, 2.0);
        paint.on(Bounds::new(
            point(px(0.0), px(0.0)),
            size(px(55.0), px(18.0)),
        ))
    }

    /// The bands of a wide chip: none of them is a border, and the radius is kept.
    #[test]
    fn bands_of_a_rounded_fill_are_one_fill() {
        let fill = kira_ui::tokens::colours::FG.hsla();
        let found = painted(vec![
            quad(0.0, area(2.0, 7.0, 106.0, 22.0), fill),
            quad(8.0, area(0.0, 0.0, 110.0, 7.0), fill),
            quad(8.0, area(0.0, 29.0, 110.0, 7.0), fill),
            quad(8.0, area(0.0, 7.0, 2.0, 22.0), fill),
            quad(8.0, area(108.0, 7.0, 2.0, 22.0), fill),
        ]);
        assert!(found.sides.is_empty(), "{:?}", found.sides);
        assert_eq!(found.fill, Some(fill));
        assert!(found.radius.iter().all(|r| (r - 4.0).abs() < 0.01));
    }

    /// A square border's strips: a short side strip is a left side, not a tall bottom one.
    #[test]
    fn strips_of_a_square_border_are_its_sides() {
        let edge = kira_ui::tokens::colours::FG_MUTED.hsla();
        let found = painted(vec![
            quad(0.0, area(0.0, 0.0, 110.0, 2.0), edge),
            quad(0.0, area(0.0, 34.0, 110.0, 2.0), edge),
            quad(0.0, area(0.0, 2.0, 2.0, 32.0), edge),
            quad(0.0, area(108.0, 2.0, 2.0, 32.0), edge),
        ]);
        let sides: Vec<_> = found
            .sides
            .iter()
            .map(|(side, (w, _))| (*side, *w))
            .collect();
        assert_eq!(
            sides,
            [("bottom", 1.0), ("left", 1.0), ("right", 1.0), ("top", 1.0)]
        );
        assert_eq!(found.fill, None);
    }
}
