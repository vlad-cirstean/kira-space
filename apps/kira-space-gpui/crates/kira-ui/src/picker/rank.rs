//! Option ranking for pickers: ranked label hits with the matched ranges, then hits in the detail,
//! subtitle or keywords; and the capped slice a long list shows.
//!
//! The web ranks with uFuzzy. No Rust fuzzy matcher is in the lock and a new dependency is out of
//! scope, so the rule is a small one: every query term must be a substring of the label, else a
//! subsequence of it.

use std::collections::HashSet;
use std::ops::Range;

use gpui::SharedString;

#[derive(Clone, Debug, Default)]
pub struct PickerOption {
    pub value: SharedString,
    pub label: SharedString,
    pub detail: Option<SharedString>,
    pub subtitle: Option<SharedString>,
    pub keywords: Vec<SharedString>,
    pub group: Option<SharedString>,
    pub current: bool,
    pub disabled: bool,
}

impl PickerOption {
    pub fn new(value: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
            ..Self::default()
        }
    }

    #[must_use]
    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    #[must_use]
    pub fn group(mut self, group: impl Into<SharedString>) -> Self {
        self.group = Some(group.into());
        self
    }

    #[must_use]
    pub fn current(mut self, current: bool) -> Self {
        self.current = current;
        self
    }

    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

#[derive(Clone, Debug)]
pub struct PickerGroup {
    pub id: SharedString,
    pub label: SharedString,
}

/// One option of the ranked list.
#[derive(Clone, Debug)]
pub struct Ranked {
    /// Index into the options given.
    pub index: usize,
    /// Byte ranges of the label that matched.
    pub ranges: Vec<Range<usize>>,
    /// Leads an empty-query list ahead of the groups: current, recent picks.
    pub lead: bool,
}

#[derive(Clone, Debug, Default)]
pub struct RankedOptions {
    pub ordered: Vec<Ranked>,
    /// An option label equals the trimmed query.
    pub exact: bool,
    /// Headed by the groups: an empty query only.
    pub grouped: bool,
}

/// Recent picks shown at the head of an empty-query list.
const RECENT_SHOWN: usize = 5;

/// Match of one term: its score (lower is better) and the matched ranges, or `None`.
fn match_term(label: &str, term: &str) -> Option<(u8, Vec<Range<usize>>)> {
    let (hay, pin) = (label.to_lowercase(), term.to_lowercase());
    // Lowercasing that changes a length would shift the ranges.
    if hay.len() != label.len() {
        return None;
    }
    if let Some(at) = hay.find(&pin) {
        let score = if hay == pin {
            0
        } else if at == 0 {
            1
        } else {
            2
        };
        let found = Range {
            start: at,
            end: at + pin.len(),
        };
        return Some((score, Vec::from([found])));
    }
    let mut ranges: Vec<Range<usize>> = Vec::new();
    let mut chars = pin.chars().peekable();
    for (at, c) in hay.char_indices() {
        let Some(&want) = chars.peek() else { break };
        if c == want {
            chars.next();
            let end = at + c.len_utf8();
            match ranges.last_mut() {
                Some(last) if last.end == at => last.end = end,
                _ => ranges.push(at..end),
            }
        }
    }
    chars.peek().is_none().then_some((3, ranges))
}

fn match_label(label: &str, query: &str) -> Option<(u8, Vec<Range<usize>>)> {
    let mut worst = 0;
    let mut ranges: Vec<Range<usize>> = Vec::new();
    for term in query.split_whitespace() {
        let (score, found) = match_term(label, term)?;
        worst = worst.max(score);
        ranges.extend(found);
    }
    ranges.sort_by_key(|r| r.start);
    let mut merged: Vec<Range<usize>> = Vec::new();
    for r in ranges {
        match merged.last_mut() {
            Some(last) if r.start <= last.end => last.end = last.end.max(r.end),
            _ => merged.push(r),
        }
    }
    Some((worst, merged))
}

fn contains_all(text: &str, query: &str) -> bool {
    let text = text.to_lowercase();
    query
        .split_whitespace()
        .all(|term| text.contains(&term.to_lowercase()))
}

/// Empty query: current options, then recent picks, then `groups` in order, the caller's order
/// inside a group. Query: label hits best first, an exact label ahead, then options whose detail,
/// subtitle or keywords hold every term; groups dissolve.
pub fn rank_options(
    options: &[PickerOption],
    groups: &[PickerGroup],
    query: &str,
    recent: &[SharedString],
) -> RankedOptions {
    let needle = query.trim();
    if needle.is_empty() {
        return RankedOptions {
            ordered: empty_query(options, groups, recent),
            exact: false,
            grouped: true,
        };
    }
    let mut hits: Vec<(u8, usize, Ranked)> = options
        .iter()
        .enumerate()
        .filter_map(|(index, o)| {
            let (score, ranges) = match_label(&o.label, needle)?;
            Some((
                score,
                o.label.len(),
                Ranked {
                    index,
                    ranges,
                    lead: false,
                },
            ))
        })
        .collect();
    hits.sort_by_key(|(score, len, r)| (*score, *len, r.index));
    let taken: HashSet<usize> = hits.iter().map(|(_, _, r)| r.index).collect();
    let mut ordered: Vec<Ranked> = hits.into_iter().map(|(_, _, r)| r).collect();
    for (index, o) in options.iter().enumerate() {
        if taken.contains(&index) {
            continue;
        }
        let extra = [o.detail.as_deref(), o.subtitle.as_deref()]
            .into_iter()
            .flatten()
            .chain(o.keywords.iter().map(SharedString::as_ref))
            .collect::<Vec<_>>()
            .join("\n");
        if contains_all(&extra, needle) {
            ordered.push(Ranked {
                index,
                ranges: Vec::new(),
                lead: false,
            });
        }
    }
    RankedOptions {
        ordered,
        exact: options.iter().any(|o| o.label == needle),
        grouped: false,
    }
}

fn empty_query(
    options: &[PickerOption],
    groups: &[PickerGroup],
    recent: &[SharedString],
) -> Vec<Ranked> {
    let mut used: HashSet<usize> = HashSet::new();
    let mut lead: Vec<usize> = Vec::new();
    for (index, o) in options.iter().enumerate() {
        if o.current && used.insert(index) {
            lead.push(index);
        }
    }
    let mut shown = 0;
    for value in recent {
        let Some(index) = options.iter().position(|o| &o.value == value) else {
            continue;
        };
        if shown >= RECENT_SHOWN || options[index].disabled || used.contains(&index) {
            continue;
        }
        shown += 1;
        used.insert(index);
        lead.push(index);
    }
    let mut buckets: Vec<Vec<usize>> = vec![Vec::new(); groups.len() + 1];
    for (index, o) in options.iter().enumerate() {
        if used.contains(&index) {
            continue;
        }
        let slot = o
            .group
            .as_ref()
            .and_then(|g| groups.iter().position(|x| &x.id == g))
            .map_or(0, |p| p + 1);
        buckets[slot].push(index);
    }
    let plain = |index: usize, lead: bool| Ranked {
        index,
        ranges: Vec::new(),
        lead,
    };
    lead.into_iter()
        .map(|i| plain(i, true))
        .chain(buckets.into_iter().flatten().map(|i| plain(i, false)))
        .collect()
}

/// A headed run of the ordered list; the lead has no heading.
#[derive(Clone, Debug)]
pub struct Section {
    pub label: Option<SharedString>,
    pub options: Vec<Ranked>,
}

/// Splits an ordered slice back into headed sections.
pub fn sectionize(
    ordered: &[Ranked],
    options: &[PickerOption],
    groups: &[PickerGroup],
) -> Vec<Section> {
    let mut sections: Vec<(Option<usize>, Section)> = Vec::new();
    for r in ordered {
        let group = options[r.index]
            .group
            .as_ref()
            .and_then(|g| groups.iter().position(|x| &x.id == g))
            .filter(|_| !r.lead);
        match sections.last_mut() {
            Some((id, section)) if *id == group => section.options.push(r.clone()),
            _ => sections.push((
                group,
                Section {
                    label: group.map(|g| groups[g].label.clone()),
                    options: vec![r.clone()],
                },
            )),
        }
    }
    sections.into_iter().map(|(_, s)| s).collect()
}

/// How many of a long list show: `step` more each time, back to `step` on a new query.
#[derive(Clone, Copy, Debug)]
pub struct Capped {
    pub cap: usize,
    pub step: usize,
}

impl Capped {
    pub fn new(step: usize) -> Self {
        Self { cap: step, step }
    }

    pub fn hidden(&self, total: usize) -> usize {
        total.saturating_sub(self.cap)
    }

    pub fn show_more(&mut self) {
        self.cap += self.step;
    }

    pub fn reset(&mut self) {
        self.cap = self.step;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options() -> Vec<PickerOption> {
        vec![
            PickerOption::new("main", "main")
                .group("local")
                .current(true),
            PickerOption::new("feature/login", "feature/login").group("local"),
            PickerOption::new("origin/main", "origin/main").group("remote"),
            PickerOption::new("fix", "fix")
                .detail("login page")
                .group("local"),
        ]
    }

    fn groups() -> Vec<PickerGroup> {
        ["local", "remote"]
            .iter()
            .map(|g| PickerGroup {
                id: (*g).into(),
                label: (*g).into(),
            })
            .collect()
    }

    fn picked(ranked: &RankedOptions) -> Vec<usize> {
        ranked.ordered.iter().map(|r| r.index).collect()
    }

    #[test]
    fn empty_query_leads_with_current_then_groups() {
        let ranked = rank_options(&options(), &groups(), "", &["fix".into()]);
        assert_eq!(picked(&ranked), [0, 3, 1, 2]);
        assert!(ranked.grouped);
        let sections = sectionize(&ranked.ordered, &options(), &groups());
        let sizes: Vec<_> = sections.iter().map(|s| s.options.len()).collect();
        assert_eq!(sizes, [2, 1, 1]);
    }

    #[test]
    fn a_query_ranks_exact_then_prefix_then_substring_and_adds_detail_hits() {
        let ranked = rank_options(&options(), &groups(), "main", &[]);
        assert_eq!(picked(&ranked), [0, 2]);
        assert!(ranked.exact);
        let ranked = rank_options(&options(), &groups(), "login", &[]);
        assert_eq!(picked(&ranked), [1, 3]);
        assert_eq!(ranked.ordered[0].ranges.len(), 1);
        assert_eq!(ranked.ordered[0].ranges[0], 8..13);
        assert!(ranked.ordered[1].ranges.is_empty());
    }

    #[test]
    fn subsequence_and_multi_term_queries_match() {
        let ranked = rank_options(&options(), &groups(), "fl", &[]);
        assert_eq!(picked(&ranked), [1]);
        assert_eq!(ranked.ordered[0].ranges, [0..1, 8..9]);
        let ranked = rank_options(&options(), &groups(), "log feat", &[]);
        assert_eq!(picked(&ranked), [1]);
    }

    #[test]
    fn cap_grows_by_step_and_resets() {
        let mut cap = Capped::new(50);
        assert_eq!(cap.hidden(120), 70);
        cap.show_more();
        assert_eq!(cap.hidden(120), 20);
        cap.reset();
        assert_eq!(cap.cap, 50);
    }
}
