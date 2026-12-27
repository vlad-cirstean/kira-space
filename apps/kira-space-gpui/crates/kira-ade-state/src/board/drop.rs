//! Plan writes for a dropped or shifted task. `order` is the full order, `days` only the touched
//! tasks (`None` is Later).

use std::collections::{BTreeMap, HashMap, HashSet};

use kira_wire::adewire::{Plan, SetPlanArgs};

use super::calendar::{LATER, offset_to_iso};

fn iso_of(today: &str, day: i64) -> Option<String> {
    (day != LATER).then(|| offset_to_iso(today, day))
}

/// `task_id` moves before `before` (or to the end) and takes `day`.
pub fn move_args(
    plan: &Plan,
    today: &str,
    task_id: &str,
    before: Option<&str>,
    day: i64,
) -> SetPlanArgs {
    let mut order = plan.order.clone();
    order.retain(|id| id != task_id);
    let at = before.and_then(|before| order.iter().position(|id| id == before));
    order.insert(at.unwrap_or(order.len()), task_id.to_string());
    SetPlanArgs {
        order_rev: plan.order_rev.clone(),
        order,
        days: BTreeMap::from([(task_id.to_string(), iso_of(today, day))]),
    }
}

/// `ids` move together, in order, to just before the first remaining task already on `to_day`.
pub fn shift_args(plan: &Plan, today: &str, ids: &[String], to_day: i64) -> SetPlanArgs {
    let moving: HashSet<&str> = ids.iter().map(String::as_str).collect();
    let mut order = plan.order.clone();
    order.retain(|id| !moving.contains(id.as_str()));
    let iso = iso_of(today, to_day);
    let at = order
        .iter()
        .position(|id| plan.day.get(id) == iso.as_ref())
        .unwrap_or(order.len());
    order.splice(at..at, ids.iter().cloned());
    SetPlanArgs {
        order_rev: plan.order_rev.clone(),
        order,
        days: ids.iter().map(|id| (id.clone(), iso.clone())).collect(),
    }
}

/// What the pointer is over when a task card is released.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DropTarget {
    Card(String),
    Band(i64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BandRule {
    pub key: i64,
    pub past: bool,
    pub day_off: bool,
}

/// No self-drops; a band refuses past days, days off and the tail band. `None` refuses.
pub fn drop_args(
    bands: &[BandRule],
    day_of: &HashMap<String, i64>,
    plan: &Plan,
    today: &str,
    dragged: &str,
    target: Option<&DropTarget>,
) -> Option<SetPlanArgs> {
    let closed = |key: i64| {
        bands
            .iter()
            .find(|b| b.key == key)
            .map(|b| b.past || b.day_off)
    };
    match target? {
        DropTarget::Card(task_id) => {
            let day = *day_of.get(task_id)?;
            (task_id != dragged && closed(day) != Some(true))
                .then(|| move_args(plan, today, dragged, Some(task_id), day))
        }
        DropTarget::Band(day) => (*day != LATER && closed(*day) == Some(false))
            .then(|| move_args(plan, today, dragged, None, *day)),
    }
}

/// One band as laid out: its vertical span and the middle of each of its cards, top to bottom.
#[derive(Clone, Debug)]
pub struct BandSlot {
    pub key: i64,
    pub top: f32,
    pub bottom: f32,
    pub cards: Vec<(String, f32)>,
}

/// The slot under `y`: in the nearest band, before the first other card whose middle is below it,
/// else at the band's end. `None` where the dragged card already sits.
pub fn resolve_slot(bands: &[BandSlot], y: f32, dragged: &str) -> Option<DropTarget> {
    let distance = |band: &BandSlot| (band.top - y).max(y - band.bottom).max(0.0);
    let band = bands
        .iter()
        .min_by(|a, b| distance(a).total_cmp(&distance(b)))?;
    let cards = &band.cards;
    let at = cards
        .iter()
        .position(|(id, middle)| id != dragged && *middle > y);
    if let Some(own) = cards.iter().position(|(id, _)| id == dragged) {
        let unmoved = match at {
            Some(at) => at == own + 1,
            None => own + 1 == cards.len(),
        };
        if unmoved {
            return None;
        }
    }
    Some(match at {
        Some(at) => DropTarget::Card(cards[at].0.clone()),
        None => DropTarget::Band(band.key),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const TODAY: &str = "2026-09-22";

    fn strings(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|s| s.to_string()).collect()
    }

    fn plan() -> Plan {
        Plan {
            day: [
                ("a", "2026-09-22"),
                ("b", "2026-09-23"),
                ("c", "2026-09-23"),
            ]
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .into(),
            order: strings(&["a", "b", "c", "d"]),
            order_rev: "r1".into(),
            ..Plan::default()
        }
    }

    #[test]
    fn a_move_inserts_before_the_target_or_appends() {
        let moved = move_args(&plan(), TODAY, "d", Some("b"), 1);
        assert_eq!(moved.order, strings(&["a", "d", "b", "c"]));
        assert_eq!(moved.days["d"], Some("2026-09-23".into()));
        assert_eq!(moved.order_rev, "r1");
        let later = move_args(&plan(), TODAY, "a", Some("zz"), LATER);
        assert_eq!(later.order, strings(&["b", "c", "d", "a"]));
        assert_eq!(later.days["a"], None);
    }

    #[test]
    fn a_shift_lands_before_the_first_task_of_the_day() {
        let shifted = shift_args(&plan(), TODAY, &strings(&["a"]), 1);
        assert_eq!(shifted.order, strings(&["a", "b", "c", "d"]));
        let block = shift_args(&plan(), TODAY, &strings(&["b", "c"]), 0);
        assert_eq!(block.order, strings(&["b", "c", "a", "d"]));
        let far = shift_args(&plan(), TODAY, &strings(&["a"]), 5);
        assert_eq!(far.order, strings(&["b", "c", "d", "a"]));
    }

    #[test]
    fn drops_refuse_closed_days_and_move_otherwise() {
        let band = |key, past, day_off| BandRule { key, past, day_off };
        let bands = [
            band(-1, true, false),
            band(0, false, false),
            band(1, false, true),
        ];
        let day_of: HashMap<String, i64> = [("a", 0), ("q", 0), ("p", -1), ("o", 1)]
            .map(|(k, v)| (k.to_string(), v))
            .into();
        let drop = |dragged: &str, target: Option<DropTarget>| {
            drop_args(&bands, &day_of, &plan(), TODAY, dragged, target.as_ref())
        };
        let card = |id: &str| Some(DropTarget::Card(id.into()));
        for target in [
            card("a"),
            card("p"),
            card("o"),
            Some(DropTarget::Band(-1)),
            Some(DropTarget::Band(1)),
            None,
        ] {
            assert_eq!(drop("a", target), None);
        }
        let onto_card = drop("d", card("a")).map(|args| args.order);
        assert_eq!(onto_card, Some(strings(&["d", "a", "b", "c"])));
        let onto_band = drop("b", Some(DropTarget::Band(0))).map(|args| args.order);
        assert_eq!(onto_band, Some(strings(&["a", "c", "d", "b"])));
    }
}
