//! Approvals view state. The queue's items live in the backend and arrive whole; this holds only
//! what the person did to the view.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use kira_wire::Json;
use kira_wire::approvals::{AnswerArgs, Item, Result as AnswerResult};
use kira_wire::prompts::{Kind, Routed};

/// Typed values of an item's declared inputs. Never persisted or logged: sent with Approve only,
/// dropped once the item settles.
#[derive(Default)]
struct Inputs(BTreeMap<String, BTreeMap<String, String>>);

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
            item.insert(name.to_owned(), value);
        }
    }

    pub fn has_input(&self, id: &str, name: &str) -> bool {
        self.inputs.0.get(id).is_some_and(|m| m.contains_key(name))
    }

    pub fn clear_inputs(&mut self, id: &str) {
        self.inputs.0.remove(id);
    }

    pub fn mark_broken(&mut self, id: &str) {
        self.broken.insert(id.to_owned());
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
                        serde_json::to_value(typed).unwrap_or(Json::Null),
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

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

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
