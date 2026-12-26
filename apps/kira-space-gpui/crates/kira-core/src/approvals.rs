//! Approvals view state. The queue's items live in the backend and arrive whole; this holds only
//! what the person did to the view.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use gpui::{AnyElement, AnyView, App, Entity, SharedString, Window};

use kira_wire::Json;
use kira_wire::approvals::{AnswerArgs, Item, Result as AnswerResult};
use kira_wire::prompts::{Kind, Routed};

use crate::work::git_credential::Secret;

/// Typed values of an item's declared inputs. Never persisted or logged: sent with Approve only,
/// dropped once the item settles.
#[derive(Default)]
struct Inputs(BTreeMap<String, BTreeMap<String, Secret>>);

impl fmt::Debug for Inputs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Inputs")
            .field("items", &self.0.len())
            .finish()
    }
}

#[derive(Debug, Default)]
pub struct ApprovalsView {
    pub minimised: bool,
    pub focus_id: Option<String>,
    answering: BTreeSet<String>,
    errors: BTreeMap<String, String>,
    /// Items whose kind code failed on the payload: the card shows an error and Deny only.
    broken: BTreeSet<String>,
    /// Per-item choices a kind body collected.
    options: BTreeMap<String, Json>,
    inputs: Inputs,
}

impl ApprovalsView {
    pub fn minimise(&mut self) {
        self.minimised = true;
    }

    pub fn open(&mut self, id: Option<&str>) {
        self.minimised = false;
        self.focus_id = id.map(str::to_owned);
    }

    pub fn is_answering(&self, id: &str) -> bool {
        self.answering.contains(id)
    }

    pub fn error_of(&self, id: &str) -> Option<&str> {
        self.errors.get(id).map(String::as_str)
    }

    pub fn option(&self, id: &str) -> Option<&Json> {
        self.options.get(id)
    }

    pub fn set_option(&mut self, id: &str, value: Json) {
        self.options.insert(id.to_owned(), value);
    }

    /// A blank value is no value: a stored input keeps what the app holds, a needed one blocks
    /// Approve.
    pub fn set_input(&mut self, id: &str, name: &str, value: String) {
        let item = self.inputs.0.entry(id.to_owned()).or_default();
        if value.trim().is_empty() {
            item.remove(name);
        } else {
            item.insert(name.to_owned(), value.into());
        }
    }

    pub fn has_input(&self, id: &str, name: &str) -> bool {
        self.inputs.0.get(id).is_some_and(|m| m.contains_key(name))
    }

    pub fn clear_inputs(&mut self, id: &str) {
        self.inputs.0.remove(id);
    }

    /// A kind could not read `id`'s payload: the card says so and offers Deny only.
    pub fn refuse_payload(id: &str, view: &Entity<Self>, cx: &mut App) {
        view.update(cx, |view, cx| {
            view.broken.insert(id.to_owned());
            cx.notify();
        });
    }

    pub fn is_broken(&self, id: &str) -> bool {
        self.broken.contains(id)
    }

    pub fn begin(&mut self, ids: &[String]) {
        for id in ids {
            self.answering.insert(id.clone());
            self.errors.remove(id);
        }
    }

    /// An answered item that stays listed is answerable again.
    pub fn done(&mut self, id: &str) {
        self.answering.remove(id);
        self.clear_inputs(id);
    }

    pub fn fail(&mut self, id: &str, message: String) {
        self.answering.remove(id);
        self.errors.insert(id.to_owned(), message);
    }

    /// Applies the per-id results of an answer call.
    pub fn settle(&mut self, results: Vec<AnswerResult>) {
        for result in results {
            if result.error.is_empty() {
                self.done(&result.id);
            } else {
                self.fail(&result.id, result.error);
            }
        }
    }

    /// The queue's push is the truth: forget state for items it no longer lists; an empty queue
    /// resets `minimised`.
    pub fn prune(&mut self, live: &[String]) {
        let keep = |id: &String| live.contains(id);
        self.answering.retain(keep);
        self.errors.retain(|id, _| keep(id));
        self.options.retain(|id, _| keep(id));
        self.inputs.0.retain(|id, _| keep(id));
        self.broken.retain(keep);
        if self.focus_id.as_ref().is_some_and(|id| !keep(id)) {
            self.focus_id = None;
        }
        if live.is_empty() {
            self.minimised = false;
        }
    }

    /// The answer call's arguments. Typed input values ride an approve only, never a deny.
    pub fn answer_args(&self, ids: &[String], approve: bool) -> AnswerArgs {
        let mut options = BTreeMap::new();
        for id in ids {
            let typed = approve
                .then(|| self.inputs.0.get(id))
                .flatten()
                .filter(|m| !m.is_empty());
            match (self.options.get(id), typed) {
                (None, None) => {}
                (Some(base), None) => {
                    options.insert(id.clone(), base.clone());
                }
                (base, Some(typed)) => {
                    let mut object = match base {
                        Some(Json::Object(map)) => map.clone(),
                        _ => serde_json::Map::new(),
                    };
                    object.insert(
                        "inputs".to_owned(),
                        Json::Object(
                            typed
                                .iter()
                                .map(|(name, value)| (name.clone(), value.expose().into()))
                                .collect(),
                        ),
                    );
                    options.insert(id.clone(), Json::Object(object));
                }
            }
        }
        AnswerArgs {
            ids: ids.to_vec(),
            approve,
            options,
        }
    }
}

/// A JSON value of a kind's payload as a grid cell; `None` draws as null.
pub fn json_cell(value: &Json) -> Option<String> {
    match value {
        Json::Null => None,
        Json::String(text) => Some(text.clone()),
        other => Some(other.to_string()),
    }
}

/// The items routed to `window_key`, oldest first.
pub fn mine<'a>(items: &'a [Item], prompts: &[Routed], window_key: &str) -> Vec<&'a Item> {
    let ids: BTreeSet<&str> = prompts
        .iter()
        .filter(|p| p.kind == Kind::APPROVAL && p.target == window_key)
        .map(|p| p.r#ref.as_str())
        .collect();
    let mut list: Vec<&Item> = items
        .iter()
        .filter(|i| ids.contains(i.id.as_str()))
        .collect();
    list.sort_by(|a, b| {
        a.created_at
            .cmp(&b.created_at)
            .then_with(|| a.id.cmp(&b.id))
    });
    list
}

/// The tone of a badge or a tag on an approval card.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    #[default]
    Neutral,
    Ok,
    Caution,
    Warn,
    Error,
}

impl Tone {
    /// The name a card's `data-tone` carries.
    pub fn name(self) -> &'static str {
        match self {
            Self::Neutral => "neutral",
            Self::Ok => "ok",
            Self::Caution => "caution",
            Self::Warn => "warn",
            Self::Error => "error",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Fact {
    pub text: SharedString,
    pub tone: Tone,
    pub icon: &'static str,
    pub tooltip: Option<SharedString>,
    /// Replaces the `approval-fact` testid.
    pub testid: Option<SharedString>,
}

/// The badge row of a card: the kind badge and its facts.
#[derive(Clone, Debug, Default)]
pub struct Verdict {
    pub label: SharedString,
    pub tone: Tone,
    /// `explain`, `read`, `write`, `schema` or `delete`.
    pub hue: Option<&'static str>,
    pub icon: &'static str,
    pub lock: bool,
    pub tooltip: Option<SharedString>,
    pub facts: Vec<Fact>,
}

/// One part of the line saying where an operation runs.
#[derive(Clone, Debug, Default)]
pub struct WherePart {
    pub text: SharedString,
    /// Names the part (`data-part`): host, database, namespace, environment.
    pub label: Option<&'static str>,
    pub chip: bool,
    /// Drawn in the data font: host, path, folder.
    pub data: bool,
    /// A connection colour.
    pub color: Option<SharedString>,
}

#[derive(Clone, Debug, Default)]
pub struct Risk {
    pub text: SharedString,
    pub tone: Tone,
    pub testid: Option<SharedString>,
    pub tooltip: Option<SharedString>,
    /// The connection limit a line reports, as its `data-limit`.
    pub limit: Option<SharedString>,
}

/// How the card of one kind of approval reads. A slice lists it; the approvals dialog draws it.
/// A method left at its default draws nothing.
pub trait ApprovalKind {
    /// The operation word: the badge when there is no verdict.
    fn operation(&self, item: &Item, cx: &App) -> SharedString;

    /// The body of the card. It reports the person's choices with `view`'s `set_option` and
    /// `set_input`.
    fn content(
        &self,
        item: &Item,
        view: &Entity<ApprovalsView>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyView;

    /// A choice offered at the left of the dialog's footer, reported with `set_option`.
    fn footer_option(
        &self,
        _item: &Item,
        _view: &Entity<ApprovalsView>,
        _cx: &mut App,
    ) -> Option<AnyElement> {
        None
    }

    fn details(&self, _item: &Item, _window: &mut Window, _cx: &mut App) -> Option<AnyView> {
        None
    }

    fn verdict(&self, _item: &Item, _cx: &App) -> Option<Verdict> {
        None
    }

    /// The target's name is data, drawn in the data font.
    fn target_data(&self) -> bool {
        false
    }

    /// The mark before the target's name.
    fn target_icon(&self, _item: &Item) -> Option<AnyElement> {
        None
    }

    fn where_parts(&self, _item: &Item, _cx: &App) -> Vec<WherePart> {
        Vec::new()
    }

    fn risks(&self, _item: &Item, _cx: &App) -> Vec<Risk> {
        Vec::new()
    }

    /// `None` shows the item's origin.
    fn requester(&self, _item: &Item, _cx: &App) -> Option<SharedString> {
        None
    }

    /// Approve and deny words where those do not fit.
    fn labels(&self, _item: &Item, _cx: &App) -> Option<(SharedString, SharedString)> {
        None
    }

    /// Secrets the agent asks for, as `(name, label)`.
    fn required_inputs(&self, _item: &Item, _cx: &App) -> Vec<(SharedString, SharedString)> {
        Vec::new()
    }

    /// The body draws its own box per section, so the card adds no frame.
    fn sections(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::id_list as ids;

    #[test]
    fn typed_inputs_ride_approve_only_and_merge_with_options() {
        let mut view = ApprovalsView::default();
        view.set_option("a", serde_json::json!({"mode": "once"}));
        view.set_input("a", "token", "s3cret".into());
        view.set_input("b", "x", "   ".into());
        let approve = view.answer_args(&ids(&["a", "b"]), true);
        assert_eq!(
            approve.options["a"],
            serde_json::json!({"mode": "once", "inputs": {"token": "s3cret"}})
        );
        assert!(!approve.options.contains_key("b"));
        let deny = view.answer_args(&ids(&["a"]), false);
        assert_eq!(deny.options["a"], serde_json::json!({"mode": "once"}));
    }

    #[test]
    fn debug_never_prints_a_typed_value() {
        let mut view = ApprovalsView::default();
        view.set_input("a", "token", "s3cret".into());
        assert!(!format!("{view:?}").contains("s3cret"));
    }

    #[test]
    fn done_drops_inputs_fail_keeps_them_and_prune_forgets_unlisted() {
        let mut view = ApprovalsView::default();
        view.set_input("a", "t", "v".into());
        view.set_input("b", "t", "v".into());
        view.begin(&ids(&["a", "b"]));
        view.done("a");
        view.fail("b", "no".into());
        assert!(!view.has_input("a", "t"));
        assert!(view.has_input("b", "t"));
        assert_eq!(view.error_of("b"), Some("no"));
        view.begin(&ids(&["b"]));
        assert_eq!(view.error_of("b"), None);
        view.open(Some("b"));
        view.minimise();
        view.prune(&[]);
        assert!(!view.has_input("b", "t"));
        assert_eq!(view.focus_id, None);
        assert!(!view.minimised);
    }
}
