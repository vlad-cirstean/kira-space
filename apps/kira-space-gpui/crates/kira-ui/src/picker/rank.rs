//! Option ranking for pickers: ranked label hits with the matched ranges, then hits in the detail,
//! subtitle or keywords; and the capped slice a long list shows.
//!
//! The web ranks with uFuzzy. No Rust fuzzy matcher is in the lock and a new dependency is out of
//! scope, so the rule is a small one: every query term must be a substring of the label, else a
//! subsequence of it.

use std::collections::HashSet;
use std::ops::Range;

use gpui::SharedString;

use crate::setters::setters;

#[derive(Clone, Debug, Default)]
pub struct PickerOption {
    pub value: SharedString,
    pub label: SharedString,
    pub detail: Option<SharedString>,
    pub subtitle: Option<SharedString>,
    /// The row's hover card; not searched.
    pub tip: Option<SharedString>,
    pub keywords: Vec<SharedString>,
    pub group: Option<SharedString>,
    pub current: bool,
    pub disabled: bool,
    /// The row's test id, instead of the one a drawn list gives all rows.
    pub testid: Option<SharedString>,
}

setters!(PickerOption {
    detail: opt_text,
    tip: opt_text,
    group: opt_text,
    current: val(bool),
    disabled: val(bool),
    testid: opt_text,
});

impl PickerOption {
    pub fn new(value: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
            ..Self::default()
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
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

/// `text` in lowercase, and per byte of it the byte range of the character it came from, since
/// lowercasing may change a length.
fn fold(text: &str) -> (String, Vec<Range<usize>>) {
    let mut lower = String::with_capacity(text.len());
    let mut from = Vec::with_capacity(text.len());
    for (at, c) in text.char_indices() {
        lower.extend(c.to_lowercase());
        from.resize(lower.len(), at..at + c.len_utf8());
    }
    (lower, from)
}

/// Match of one term: its score (lower is better) and the matched ranges, or `None`.
fn match_term(label: &str, term: &str) -> Option<(u8, Vec<Range<usize>>)> {
    let ((hay, from), (pin, _)) = (fold(label), fold(term));
    if pin.is_empty() {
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
        let found = from[at].start..from[at + pin.len() - 1].end;
        return Some((score, Vec::from([found])));
    }
    let (start, end) = one_typo(hay.as_bytes(), pin.as_bytes())?;
    let found = from[start].start..from[end - 1].end;
    Some((3, Vec::from([found])))
}

/// The first stretch of `hay` that is `pin` with one typo past its first letter: a swap from three
/// letters, an extra letter in the label from four, a wrong or missing letter from five.
fn one_typo(hay: &[u8], pin: &[u8]) -> Option<(usize, usize)> {
    let n = pin.len();
    if n < 3 || !pin.iter().all(u8::is_ascii_alphabetic) {
        return None;
    }
    let typed = u8::is_ascii_alphanumeric;
    (0..hay.len())
        .filter(|&at| hay[at] == pin[0])
        .find_map(|at| {
            let rest = &hay[at..];
            let end = |len: usize| Some((at, at + len));
            let same = |skip_hay: usize, skip_pin: usize| {
                rest.get(skip_hay..)
                    .is_some_and(|r| r.starts_with(&pin[skip_pin..]))
            };
            for i in 1..n {
                if !rest.starts_with(&pin[..i]) {
                    break;
                }
                if n >= 5 && rest.get(i).is_some_and(typed) && same(i + 1, i + 1) {
                    return end(n);
                }
                let swapped = i + 1 < n
                    && rest.get(i) == Some(&pin[i + 1])
                    && rest.get(i + 1) == Some(&pin[i]);
                if swapped && same(i + 2, i + 2) {
                    return end(n);
                }
                if n >= 5 && same(i, i + 1) {
                    return end(n - 1);
                }
                if n >= 4 && rest.get(i).is_some_and(typed) && same(i + 1, i) {
                    return end(n + 1);
                }
            }
            None
        })
}

/// A query's words, split at punctuation; a query of punctuation alone is one word.
fn terms(query: &str) -> Vec<&str> {
    let words: Vec<&str> = query
        .split(|c: char| !c.is_alphanumeric() && c != '\'')
        .filter(|word| !word.is_empty())
        .collect();
    if words.is_empty() {
        query.split_whitespace().collect()
    } else {
        words
    }
}

fn match_label(label: &str, query: &str) -> Option<(u8, Vec<Range<usize>>)> {
    let mut worst = 0;
    let mut ranges: Vec<Range<usize>> = Vec::new();
    for term in terms(query) {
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
    fn one_typo_and_multi_term_queries_match() {
        assert!(
            rank_options(&options(), &groups(), "fl", &[])
                .ordered
                .is_empty()
        );
        // Swapped, extra, wrong and missing letters; never a scattered subsequence.
        for typo in ["lgoin", "featre", "featuer", "feamure", "featture"] {
            assert_eq!(
                picked(&rank_options(&options(), &groups(), typo, &[])),
                [1],
                "{typo}"
            );
        }
        for miss in ["ftrlg", "feaxxre", "xeature"] {
            assert!(match_label("feature/login", miss).is_none(), "{miss}");
        }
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
