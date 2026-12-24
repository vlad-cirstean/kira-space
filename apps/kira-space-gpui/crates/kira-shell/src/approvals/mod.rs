//! The window's agent approvals: one dialog for every item routed here, or a toast while it is
//! minimised or the user types. Closing minimises, never answers.

mod card;
mod dialog;
mod exec;
mod exec_card;
mod exec_glyphs;
mod exec_value;
mod kinds;
mod panels;
mod response;

pub(crate) use kinds::kinds;

use std::collections::HashMap;
use std::time::Duration;

use gpui::{
    AnyElement, AnyView, AppContext as _, Context, Entity, IntoElement as _, ParentElement as _,
    Styled as _, Subscription, Window, div,
};
use kira_core::approvals::{ApprovalsView, mine};
use kira_core::clock::Clock;
use kira_core::slices::SliceWindow;
use kira_core::text::t;
use kira_i18n::format;
use kira_i18n::messages::catalog::workbench;
use kira_query::hydrate::{Hydrated, hydrate};
use kira_query::{client, hub};
use kira_ui::mark::{mark, text};
use kira_ui::timer::Interval;
use kira_ui::tokens::colours;
use kira_wire::approvals::Item;
use kira_wire::bridge::{APPROVALS_SERVICE_ANSWER, APPROVALS_SERVICE_LIST, PROMPTS_SERVICE_LIST};
use kira_wire::channels::{APPROVALS_CHANGED, PROMPTS_CHANGED, PROMPTS_REVEAL};
use kira_wire::prompts::Routed;

use crate::prompts::{Typing, toast};

/// The router's id of an approval: this and the item's id.
const PREFIX: &str = "approval:";

/// The one dialog the gate holds back, whatever item it shows.
const WANT: &str = "approvals";

/// What the window draws for approvals now.
#[derive(Default)]
pub(crate) struct Surface {
    pub(crate) dialog: Option<AnyElement>,
    pub(crate) toast: Option<AnyElement>,
}

impl Surface {
    pub(crate) fn is_empty(&self) -> bool {
        self.dialog.is_none() && self.toast.is_none()
    }
}

/// A kind's body and details views, built when an item is first shown.
#[derive(Default)]
struct Body {
    /// What the views were built from: a re-sent item may carry another payload.
    payload: kira_wire::Json,
    content: Option<AnyView>,
    details: Option<AnyView>,
}

/// Seconds until `expires_at`; `None` for an item that never expires. The backend decides expiry.
fn seconds_left(expires_at: i64, now: i64) -> Option<i64> {
    (expires_at > 0).then(|| ((expires_at - now).max(0) + 999) / 1000)
}

pub(crate) struct Approvals {
    window_key: String,
    items: Hydrated<Vec<Item>>,
    prompts: Hydrated<Vec<Routed>>,
    view: Entity<ApprovalsView>,
    typing: Typing,
    /// The group last shown: an answered item leaves the list, so focus alone cannot say where to
    /// stay.
    /// The prompt host's layer is the top one.
    top: bool,
    group: Option<String>,
    bodies: HashMap<String, Body>,
    /// The item whose details are open.
    details: Option<String>,
    /// Ticks the countdowns while anything waits.
    clock: Option<Interval>,
    _subscriptions: Vec<Subscription>,
}

impl Approvals {
    pub(crate) fn new(win: &SliceWindow, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let items = hydrate(APPROVALS_CHANGED, APPROVALS_SERVICE_LIST, [], cx);
        let prompts = hydrate(PROMPTS_CHANGED, PROMPTS_SERVICE_LIST, [], cx);
        let mut state = ApprovalsView::default();
        state.window_key.clone_from(&win.key);
        let view = cx.new(|_| state);
        let revealed = view.downgrade();
        let subscriptions = vec![
            items.observe(cx),
            prompts.observe(cx),
            items.on_change(cx, |this, cx| this.prune(cx)),
            cx.observe(&view, |_, _, cx| cx.notify()),
            hub::subscribe(PROMPTS_REVEAL, cx, move |push, cx| {
                let Ok(event) = push.payload else { return };
                if let Some(id) = event.id.strip_prefix(PREFIX) {
                    revealed
                        .update(cx, |view, cx| {
                            view.open(Some(id));
                            cx.notify();
                        })
                        .ok();
                }
            }),
        ];
        Self {
            window_key: win.key.clone(),
            items,
            prompts,
            view,
            typing: Typing::new(window, cx),
            top: false,
            group: None,
            bodies: HashMap::new(),
            details: None,
            clock: None,
            _subscriptions: subscriptions,
        }
    }

    fn prune(&mut self, cx: &mut Context<Self>) {
        let items = self.items.state(cx).value.as_deref().unwrap_or_default();
        let live: Vec<String> = items.iter().map(|item| item.id.clone()).collect();
        self.bodies.retain(|id, _| live.contains(id));
        self.view.update(cx, |view, cx| {
            view.prune(&live);
            cx.notify();
        });
    }

    fn mine(&self, cx: &Context<Self>) -> Vec<Item> {
        let items = self.items.state(cx).value.as_deref().unwrap_or_default();
        let prompts = self.prompts.state(cx).value.as_deref().unwrap_or_default();
        mine(items, prompts, &self.window_key)
            .into_iter()
            .cloned()
            .collect()
    }

    fn minimise(&mut self, cx: &mut Context<Self>) {
        self.view.update(cx, |view, cx| {
            view.minimise();
            cx.notify();
        });
    }

    fn open(&mut self, id: Option<&str>, cx: &mut Context<Self>) {
        self.view.update(cx, |view, cx| {
            view.open(id);
            cx.notify();
        });
    }

    /// Answers `ids` with one decision; a refused item stays listed with its error.
    fn answer(&mut self, ids: Vec<String>, approve: bool, cx: &mut Context<Self>) {
        let args = self.view.update(cx, |view, cx| {
            view.begin(&ids);
            cx.notify();
            view.answer_args(&ids, approve)
        });
        let call = client::call(APPROVALS_SERVICE_ANSWER, (args,), cx);
        cx.spawn(async move |this, cx| {
            let answer = call.wait().await;
            this.update(cx, |this, cx| {
                this.view.update(cx, |view, cx| {
                    match answer {
                        Ok(results) => view.settle(results),
                        Err(error) => {
                            for id in &ids {
                                view.fail(id, error.to_string());
                            }
                        }
                    }
                    cx.notify();
                });
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn surface(
        &mut self,
        covered: bool,
        top: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Surface {
        self.top = top;
        let mine = self.mine(cx);
        if mine.is_empty() {
            self.clock = None;
            self.group = None;
            self.typing.ready(None, window, cx);
            return Surface::default();
        }
        if self.clock.is_none() {
            let second = Duration::from_secs(1);
            self.clock = Some(Interval::new(second, cx, |_, cx| cx.notify()));
        }
        let minimised = self.view.read(cx).minimised;
        let want = (!minimised && !covered).then_some(WANT);
        if self.typing.ready(want, window, cx) {
            Surface {
                dialog: Some(self.dialog(&mine, window, cx)),
                toast: None,
            }
        } else {
            Surface {
                dialog: None,
                toast: Some(self.toast(&mine, want.is_some(), cx)),
            }
        }
    }

    fn toast(&self, mine: &[Item], deferred: bool, cx: &mut Context<Self>) -> AnyElement {
        let muted = |testid: &'static str, value: String| {
            let words = div()
                .text_color(colours::FG_MUTED.hsla())
                .child(text(value));
            mark(testid, words).into_any_element()
        };
        let count = t(
            cx,
            workbench::APPROVALS_TOAST_COUNT_STATUS,
            &[("count", mine.len().into())],
        );
        let mut words =
            vec![mark("approvals-toast-count", div().child(text(count))).into_any_element()];
        if deferred {
            let typing = t(cx, workbench::PROMPTS_TOAST_TYPING_STATUS, &[]);
            words.push(muted("approvals-toast-typing", typing));
        }
        let now = Clock::now(cx).as_millisecond();
        let soonest = mine
            .iter()
            .filter_map(|item| seconds_left(item.expires_at, now))
            .min();
        if let Some(left) = soonest {
            let time = format::elapsed(left as f64 * 1000.0);
            let next = t(
                cx,
                workbench::APPROVALS_TOAST_EXPIRES_STATUS,
                &[("time", time.into())],
            );
            words.push(muted("approvals-toast-expires", next));
        }
        toast(
            "approvals-toast",
            words,
            "approvals-toast-review",
            cx,
            |this, cx| {
                // Asked for by hand: past the gate, whatever holds the focus.
                this.typing.gated.update(Some(WANT), true);
                this.typing.gated.force();
                this.open(None, cx);
            },
        )
    }
}
