//! Split panes over gpui-component's resizable group, which clamps each pane to its range and
//! shares a container resize. Added: the mark, plain-data panes, a size the host may change later
//! and a callback when a drag ends.

use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, AppContext as _, Axis, ElementId, Entity, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, RenderOnce, Role, SharedString, Styled as _, Window,
    div, px,
};
use gpui_component::resizable::{ResizableState, h_resizable, resizable_panel, v_resizable};

use gpui_base::{ResizeHandleRenderer, ResizeHandleState};

use crate::mark::{Widget, mark};
use crate::style::KiraStyle as _;
use crate::tokens::colours;

/// One pane: initial size and the range a drag may take it to, along the split axis.
pub struct SplitPane {
    pub content: AnyElement,
    pub size: Option<f32>,
    pub min: f32,
    pub max: Option<f32>,
    /// Keeps its size when the container resizes.
    pub fixed: bool,
    /// A hidden pane takes no room and keeps its size for when it shows again.
    pub visible: bool,
    /// Accessible name of the divider that resizes this pane.
    pub divider_label: Option<SharedString>,
    /// Test id of that divider, in place of the group's numbered one.
    pub divider_testid: Option<SharedString>,
    /// Test id of the pane, in place of the group's numbered one.
    pub testid: Option<SharedString>,
}

/// What an arrow key moves a focused divider by.
const KEY_STEP: f32 = 10.0;

impl SplitPane {
    pub fn new(content: impl IntoElement) -> Self {
        Self {
            content: content.into_any_element(),
            size: None,
            min: 80.0,
            max: None,
            fixed: false,
            visible: true,
            divider_label: None,
            divider_testid: None,
            testid: None,
        }
    }

    #[must_use]
    pub fn divider_label(mut self, label: impl Into<SharedString>) -> Self {
        self.divider_label = Some(label.into());
        self
    }

    #[must_use]
    pub fn divider_testid(mut self, testid: impl Into<SharedString>) -> Self {
        self.divider_testid = Some(testid.into());
        self
    }

    #[must_use]
    pub fn testid(mut self, testid: impl Into<SharedString>) -> Self {
        self.testid = Some(testid.into());
        self
    }

    #[must_use]
    pub fn size(mut self, size: f32) -> Self {
        self.size = Some(size);
        self
    }

    #[must_use]
    pub fn range(mut self, min: f32, max: f32) -> Self {
        self.min = min;
        self.max = Some(max);
        self
    }

    /// The smallest size, with no upper bound.
    #[must_use]
    pub fn min_size(mut self, min: f32) -> Self {
        self.min = min;
        self
    }

    #[must_use]
    pub fn fixed(mut self) -> Self {
        self.fixed = true;
        self
    }

    #[must_use]
    pub fn visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }
}

/// The sizes of every pane after a drag, in pane order; a hidden pane reads 0.
type OnResize = Rc<dyn Fn(&[f32], &mut Window, &mut App)>;

struct Sizes {
    state: Entity<ResizableState>,
    /// The sizes last asked for, to apply only a change.
    asked: Vec<Option<f32>>,
    /// The panes shown at least once: the library gives one that starts hidden its minimum size.
    seen: Vec<bool>,
}

#[derive(IntoElement)]
pub struct SplitPanes {
    testid: SharedString,
    axis: Axis,
    panes: Vec<SplitPane>,
    on_resize: Option<OnResize>,
    gutter: Option<f32>,
}

/// Panes side by side (`Axis::Horizontal`) or stacked (`Axis::Vertical`). The test id carries
/// `data-pane` with the axis name.
pub fn split_panes(
    testid: impl Into<SharedString>,
    axis: Axis,
    panes: Vec<SplitPane>,
) -> SplitPanes {
    SplitPanes {
        testid: testid.into(),
        axis,
        panes,
        on_resize: None,
        gutter: None,
    }
}

impl SplitPanes {
    /// An empty gap of `width` between panes, in place of the divider line.
    #[must_use]
    pub fn gutter(mut self, width: f32) -> Self {
        self.gutter = Some(width);
        self
    }

    /// No divider line and no room for one. The divider still resizes.
    #[must_use]
    pub fn unruled(self) -> Self {
        self.gutter(0.0)
    }

    /// Called when a drag of a divider ends, for a host that saves the sizes. A `size` it passes
    /// back later moves the divider.
    #[must_use]
    pub fn on_resize(mut self, f: impl Fn(&[f32], &mut Window, &mut App) + 'static) -> Self {
        self.on_resize = Some(Rc::new(f));
        self
    }
}

/// Hands the host the pane sizes, hairlines left out, after a resize.
type Report = Rc<dyn Fn(&Entity<ResizableState>, &mut Window, &mut App)>;

/// A divider after the pane at `index`, resizing that one or the next (`target`).
struct Divider {
    index: usize,
    target: usize,
    label: Option<SharedString>,
    testid: Option<SharedString>,
    /// The sized pane's smallest and largest size, and the one asked for.
    range: (f32, Option<f32>, f32),
}

/// The pointer handle's line by drag state: nothing at rest, where the pane's border shows. It
/// starts back on that border, the size of the divider's mark, so a spec reads its colour there.
fn hairline() -> ResizeHandleRenderer {
    Rc::new(|handle, _, _| {
        let colour = match handle.state() {
            ResizeHandleState::Idle => None,
            ResizeHandleState::Hovered => Some(colours::RESIZE_HOVER),
            ResizeHandleState::Pressed | ResizeHandleState::Dragging => {
                Some(colours::RESIZE_ACTIVE)
            }
        };
        let line = div()
            .flex_none()
            .when_some(colour, |line, colour| line.bg(colour.hsla()));
        let line = match handle.axis() {
            Axis::Horizontal => line.w(px(1.0)).h_full().ml(px(-1.0)),
            Axis::Vertical => line.h(px(2.0)).w_full().mt(px(-2.0)),
        };
        Some(line.into_any_element())
    })
}

/// The keyboard's hold on a divider, over the hairline. The pointer drag is the library's.
fn divider(
    testid: &SharedString,
    at: Divider,
    axis: Axis,
    state: &Entity<ResizableState>,
    report: Option<Report>,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let Divider {
        index,
        target,
        label,
        testid: own,
        range: (min, max, asked),
    } = at;
    let size = state.read(cx).sizes().get(target).copied();
    let now = size.map_or(asked, f32::from).round().to_string();
    // Two dividers may share a test id, so focus and element id go by position.
    let key = SharedString::from(format!("{testid}-handle-{index}"));
    let id = own.unwrap_or_else(|| key.clone());
    let focus = window
        .use_keyed_state(ElementId::Name(key.clone()), cx, |_, cx| {
            cx.focus_handle().tab_stop(true)
        })
        .read(cx)
        .clone();
    let (back, on) = match axis {
        Axis::Horizontal => ("left", "right"),
        Axis::Vertical => ("up", "down"),
    };
    let state = state.clone();
    let el = div()
        .id(ElementId::Name(key))
        .absolute()
        .track_focus(&focus)
        .on_key_down(move |event, window, cx| {
            // `Home` and `End` take the sized pane to the ends of its range.
            let (step, end) = match event.keystroke.key.as_str() {
                key if key == back => (-KEY_STEP, None),
                key if key == on => (KEY_STEP, None),
                "home" => (0.0, Some(0.0)),
                "end" => (
                    0.0,
                    Some(f32::from(
                        window
                            .viewport_size()
                            .height
                            .max(window.viewport_size().width),
                    )),
                ),
                _ => return,
            };
            cx.stop_propagation();
            // A step toward a pane shrinks it.
            let step = if target == index { step } else { -step };
            state.update(cx, |state, cx| {
                if let Some(size) = state.sizes().get(target).copied() {
                    let size = end.map_or(size + px(step), px);
                    state.resize_panel(target, size, window, cx);
                }
            });
            if let Some(report) = &report {
                report(&state, window, cx);
            }
        })
        .when(focus.is_focused(window), |el| el.bg(colours::FOCUS.hsla()));
    let el = match axis {
        Axis::Horizontal => el.top_0().bottom_0().right_0().w(px(1.0)),
        Axis::Vertical => el.left_0().right_0().bottom_0().h(px(2.0)),
    };
    let mut marked = mark(id, el)
        .focus(&focus)
        .widget(Widget {
            role: Some(Role::Splitter),
            label,
            ..Widget::default()
        })
        .data("slot", "resizable-handle")
        .data("valuenow", now)
        .data("valuemin", min.round().to_string());
    if let Some(max) = max {
        marked = marked.data("valuemax", max.round().to_string());
    }
    marked
}

impl RenderOnce for SplitPanes {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = ElementId::Name(format!("{}-group", self.testid).into());
        let sizes = window.use_keyed_state(
            ElementId::Name(format!("{}-sizes", self.testid).into()),
            cx,
            |_, cx| Sizes {
                state: cx.new(|_| ResizableState::default()),
                asked: Vec::new(),
                seen: Vec::new(),
            },
        );
        let state = sizes.read(cx).state.clone();
        let mut group = match self.axis {
            Axis::Horizontal => h_resizable(id),
            Axis::Vertical => v_resizable(id),
        }
        .with_state(&state)
        .with_handle_appearance(hairline());
        // Like the web divider, a 1px hairline takes layout space at the end of each pane that
        // has another one after it; the handle sits on the pane's far edge.
        let shown: Vec<bool> = self.panes.iter().map(|pane| pane.visible).collect();
        let split: Vec<bool> = (0..shown.len())
            .map(|at| shown[at] && shown[at + 1..].contains(&true))
            .collect();
        let lines: Vec<f32> = split
            .iter()
            .map(|split| {
                if *split {
                    self.gutter.unwrap_or(1.0)
                } else {
                    0.0
                }
            })
            .collect();
        let asked: Vec<Option<f32>> = self.panes.iter().map(|pane| pane.size).collect();
        // `update`, not `as_mut`: a mutable borrow notifies, which drew a second frame.
        let (before, seen) = sizes.update(cx, |sizes, _| {
            let seen = sizes.seen.clone();
            sizes.seen.resize(shown.len(), false);
            for (seen, shown) in sizes.seen.iter_mut().zip(&shown) {
                *seen |= *shown;
            }
            (std::mem::replace(&mut sizes.asked, asked.clone()), seen)
        });
        for (index, size) in asked.iter().enumerate() {
            let revealed = seen.get(index) == Some(&false);
            if let (Some(size), Some(Some(old))) = (*size, before.get(index))
                && (*old != size || revealed)
                && shown[index]
            {
                let (state, want) = (state.clone(), px(size + lines[index]));
                window.defer(cx, move |window, cx| {
                    state.update(cx, |state, cx| state.resize_panel(index, want, window, cx));
                });
            }
        }
        let report = self.on_resize.map(|on_resize| {
            let lines = lines.clone();
            Rc::new(
                move |state: &Entity<ResizableState>, window: &mut Window, cx: &mut App| {
                    let sizes: Vec<f32> = state
                        .read(cx)
                        .sizes()
                        .iter()
                        .zip(&lines)
                        .map(|(size, line)| (f32::from(*size) - line).max(0.0))
                        .collect();
                    on_resize(&sizes, window, cx);
                },
            ) as Report
        });
        // Each divider resizes the sized pane beside it, the one before it first.
        let dividers: Vec<Option<Divider>> = (0..self.panes.len())
            .map(|at| {
                if !split[at] {
                    return None;
                }
                let next = (at + 1..self.panes.len()).find(|next| shown[*next]);
                [Some(at), next]
                    .into_iter()
                    .flatten()
                    .find(|pane| self.panes[*pane].size.is_some())
                    .map(|target| Divider {
                        index: at,
                        target,
                        label: self.panes[target].divider_label.clone(),
                        testid: self.panes[target].divider_testid.clone(),
                        range: (
                            self.panes[target].min,
                            self.panes[target].max,
                            self.panes[target].size.unwrap_or_default(),
                        ),
                    })
            })
            .collect();
        for ((index, pane), divider_at) in self.panes.into_iter().enumerate().zip(dividers) {
            let line = lines[index];
            let divider = divider_at.map(|at| {
                divider(
                    &self.testid,
                    at,
                    self.axis,
                    &state,
                    report.clone(),
                    window,
                    cx,
                )
            });
            let max = pane.max.map_or(Pixels::MAX, |max| px(max + line));
            let mut panel = resizable_panel()
                .size_range(px(pane.min + line)..max)
                .visible(pane.visible);
            if let Some(size) = pane.size {
                panel = panel.size(px(size + line));
            }
            if pane.fixed {
                panel = panel.fixed();
            }
            let content = gpui::div()
                .size_full()
                .overflow_hidden()
                .border_color(colours::BORDER.hsla())
                .when(line > 0.0 && self.gutter.is_none(), |el| match self.axis {
                    Axis::Horizontal => el.rule_right(),
                    Axis::Vertical => el.rule_bottom(),
                })
                .child(pane.content);
            // A mark per pane, as the web twin's pane box, so a spec reads where it starts.
            // The divider sits beside the content, on its border line, which the content clips.
            let slot = gpui::div()
                .size_full()
                .relative()
                .when(self.gutter.is_some(), |el| match self.axis {
                    Axis::Horizontal => el.pr(px(line)),
                    Axis::Vertical => el.pb(px(line)),
                })
                .child(mark(
                    pane.testid
                        .unwrap_or_else(|| format!("{}-pane-{index}", self.testid).into()),
                    content,
                ))
                .children(divider);
            group = group.child(panel.child(slot));
        }
        if let Some(report) = report {
            group = group.on_resize(move |state, window, cx| report(state, window, cx));
        }
        let name = if self.axis == Axis::Horizontal {
            "horizontal"
        } else {
            "vertical"
        };
        mark(self.testid, group).pane(name)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use gpui::{
        Axis, Context, IntoElement, Modifiers, MouseButton, ParentElement as _, Render,
        Styled as _, TestAppContext, Window, div, point, px,
    };

    use super::{SplitPane, split_panes};

    struct Host {
        reported: Rc<RefCell<Vec<Vec<f32>>>>,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let reported = self.reported.clone();
            let panes = vec![
                SplitPane::new(div()).size(200.0).range(100.0, 400.0),
                SplitPane::new(div()),
            ];
            div().w(px(600.0)).h(px(200.0)).child(
                split_panes("split", Axis::Horizontal, panes)
                    .on_resize(move |sizes, _, _| reported.borrow_mut().push(sizes.to_vec())),
            )
        }
    }

    /// A release the window never delivers: the next move without the button ends the drag, and
    /// the divider stays where the last held move left it.
    #[gpui::test]
    fn a_lost_mouse_up_ends_the_drag(cx: &mut TestAppContext) {
        cx.update(|app| {
            gpui_component::init(app);
            crate::theme::apply(app);
        });
        let reported = Rc::new(RefCell::new(Vec::new()));
        let (_, cx) = cx.add_window_view(|_, _| Host {
            reported: reported.clone(),
        });
        cx.run_until_parked();
        let at = |x: f32| point(px(x), px(50.0));
        let held = Some(MouseButton::Left);
        cx.simulate_mouse_down(at(198.0), MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(at(230.0), held, Modifiers::default());
        cx.simulate_mouse_move(at(250.0), held, Modifiers::default());
        cx.run_until_parked();
        assert!(reported.borrow().is_empty());
        cx.simulate_mouse_move(at(330.0), None, Modifiers::default());
        cx.run_until_parked();
        cx.simulate_mouse_move(at(380.0), None, Modifiers::default());
        cx.run_until_parked();
        let reported = reported.borrow();
        assert_eq!(reported.len(), 1);
        assert!(
            reported[0][0] > 200.0 && reported[0][0] < 260.0,
            "{reported:?}"
        );
    }
}
