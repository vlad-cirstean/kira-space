//! Which ref a branch is reviewed against.

use kira_base::sync::lock;
use kira_svc_gitclient::Call;
use kira_svc_gitsession::find_branch_ref;
use kira_wire::gitreview::{BaseResolution, Candidate, RangeState, Reason};
use kira_wire::porcelain::RefRow;

use crate::entry::RepoReview;
use crate::error::ReviewError;

/// What [`classify`] reads: a ref snapshot and two settled facts.
pub struct Input<'a> {
    /// The branch under review.
    pub branch: &'a RefRow,
    pub branches: &'a [RefRow],
    pub remote_branches: &'a [RefRow],
    /// What `origin/HEAD` names; empty when unset.
    pub origin_head: &'a str,
    /// The configured base names, in order.
    pub candidates: &'a [String],
}

#[derive(Debug, PartialEq)]
pub struct Choice {
    /// `None` exactly when the reason is none.
    pub base: Option<String>,
    pub reason: Reason,
    /// The picker's shortlist.
    pub candidates: Vec<Candidate>,
}

impl Input<'_> {
    fn find(&self, name: &str) -> Option<&RefRow> {
        let mut rows = self.branches.iter().chain(self.remote_branches);
        rows.find(|row| row.short_name == name)
    }
}

/// An upstream without its namespace, as `merge-base` takes it, and without the remote too.
fn upstream_names(upstream: &str) -> (&str, &str) {
    if let Some(name) = upstream.strip_prefix("refs/heads/") {
        return (name, name);
    }
    match upstream.strip_prefix("refs/remotes/") {
        Some(rest) => (
            rest,
            rest.split_once('/').map_or(upstream, |(_, name)| name),
        ),
        None => (upstream, upstream),
    }
}

/// The upstream when it is another ref that exists, else `origin/HEAD`, else the first configured
/// name that exists.
pub fn classify(input: &Input<'_>) -> Choice {
    let upstream = input.branch.upstream.as_deref().map(upstream_names);
    let found = upstream.and_then(|(name, bare)| Some((input.find(name)?, name, bare)));
    let origin = Some(input.origin_head).filter(|name| !name.is_empty());
    let defaults = origin
        .into_iter()
        .chain(input.candidates.iter().map(String::as_str));

    let own = &input.branch.short_name;
    let (base, reason) = match found {
        Some((_, name, bare)) if bare != own => (Some(name), Reason::UPSTREAM),
        _ => match defaults.clone().find(|name| input.find(name).is_some()) {
            Some(name) => (Some(name), Reason::DEFAULT_BRANCH),
            None => (None, Reason::NONE),
        },
    };

    let mut candidates: Vec<Candidate> = Vec::new();
    let mut push = |name: &str, kind: &str, reason: Reason| {
        if candidates.iter().all(|one| one.r#ref != name) {
            candidates.push(Candidate {
                r#ref: name.to_owned(),
                kind: kind.to_owned(),
                reason,
            });
        }
    };
    if let Some((row, _, _)) = found {
        push(&row.short_name, &row.kind, Reason::UPSTREAM);
    }
    for name in defaults {
        if let Some(row) = input.find(name) {
            push(name, &row.kind, Reason::DEFAULT_BRANCH);
        }
    }
    if let Some(row) = input.branches.iter().find(|row| row.is_head) {
        push(&row.short_name, &row.kind, Reason::DEFAULT_BRANCH);
    }

    Choice {
        base: base.map(str::to_owned),
        reason,
        candidates,
    }
}

impl RepoReview {
    /// `review.resolveBase`, computed on every call; `base` is the person's own choice.
    pub async fn resolve_base(
        &self,
        call: &Call,
        branch: &str,
        base: Option<&str>,
    ) -> Result<BaseResolution, ReviewError> {
        let configured = self.entry.review_base_candidates();
        let generation = self.entry.generation();
        let refs = self.entry.refs(call).await?;
        let resolution = |base: Option<String>, reason, kind: &str, count, candidates| {
            Ok(BaseResolution {
                branch: branch.to_owned(),
                base,
                reason,
                range: RangeState {
                    kind: kind.to_owned(),
                    commit_count: count,
                },
                candidates,
            })
        };
        let Some(row) = find_branch_ref(&refs, branch) else {
            return resolution(None, Reason::NONE, "ask", None, Vec::new());
        };
        let mut input = Input {
            branch: row,
            branches: &refs.branches,
            remote_branches: &refs.remote_branches,
            origin_head: "",
            candidates: &[],
        };
        // `origin/HEAD` is read only when the upstream does not settle it.
        let origin_head = if classify(&input).reason == Reason::UPSTREAM {
            String::new()
        } else {
            self.entry.origin_head(call).await?
        };
        input.origin_head = &origin_head;
        input.candidates = &configured;
        let natural = classify(&input);
        // The shortlist stays the natural one under an override, so the picker does not jump.
        let (base, reason) = match base {
            Some(base) => (Some(base.to_owned()), Reason::OVERRIDE),
            None => (natural.base, natural.reason),
        };
        let candidates = natural.candidates;
        let Some(base) = base else {
            return resolution(None, reason, "ask", None, candidates);
        };
        // An unrelated pair is never counted.
        if self.entry.merge_base(call, &base, branch).await?.is_none() {
            return resolution(Some(base), reason, "unrelated", None, candidates);
        }
        let count = self.entry.count_range(call, &base, branch).await?;
        if count == 0 {
            return resolution(Some(base), reason, "empty", None, candidates);
        }
        {
            let mut kept = lock(&self.state.count);
            if self.entry.generation() == generation {
                *kept = Some((base.clone(), branch.to_owned(), count));
            }
        }
        resolution(Some(base), reason, "ready", Some(count), candidates)
    }

    /// The count of the last ready range, for a graph that would count the same again.
    pub fn take_range_count(&self, base: &str, branch: &str) -> Option<i64> {
        let kept = lock(&self.state.count);
        let (from, to, count) = kept.as_ref()?;
        (from == base && to == branch).then_some(*count)
    }
}
