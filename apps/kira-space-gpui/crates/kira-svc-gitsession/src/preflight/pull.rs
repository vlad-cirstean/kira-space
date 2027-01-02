use std::borrow::Cow;

use kira_wire::gitpreflight::{
    PullBlocker, PullPreflight, PullRoute, PullStrategy, PullStrategySource,
};

/// The values of the three keys that decide a strategy, as git stores them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PullConfig {
    pub branch_rebase: Option<String>,
    pub pull_rebase: Option<String>,
    /// Only `only` changes the outcome.
    pub pull_ff: Option<String>,
}

/// The strategy a `rebase` value asks for; `None` decides nothing.
pub fn map_rebase_value(value: Option<&str>) -> Option<PullStrategy> {
    match value?.to_lowercase().as_str() {
        "false" | "no" | "off" | "0" => Some(PullStrategy::MERGE),
        "true" | "yes" | "on" | "1" | "interactive" | "i" | "merges" | "m" => {
            Some(PullStrategy::REBASE)
        }
        _ => None,
    }
}

fn wants_rebase_merges(value: Option<&str>) -> bool {
    value.is_some_and(|v| matches!(v.to_lowercase().as_str(), "merges" | "m"))
}

/// Whether the configuration chose a rebase with a `merges` key.
pub fn resolve_rebase_merges(
    strategy: &PullStrategy,
    source: &PullStrategySource,
    config: &PullConfig,
) -> bool {
    *strategy == PullStrategy::REBASE
        && ((*source == PullStrategySource::BRANCH_CONFIG
            && wants_rebase_merges(config.branch_rebase.as_deref()))
            || (*source == PullStrategySource::PULL_CONFIG
                && wants_rebase_merges(config.pull_rebase.as_deref())))
}

/// The first of: this call's choice, the setting unless `auto`, `branch.<name>.rebase`,
/// `pull.rebase`, `pull.ff=only`, else fast forward only.
pub fn resolve_pull_strategy(
    explicit: Option<PullStrategy>,
    setting: &str,
    config: &PullConfig,
) -> (PullStrategy, PullStrategySource) {
    if let Some(strategy) = explicit {
        return (strategy, PullStrategySource::EXPLICIT);
    }
    if !setting.is_empty() && setting != "auto" {
        let strategy = PullStrategy(Cow::Owned(setting.to_owned()));
        return (strategy, PullStrategySource::SETTING);
    }
    if let Some(strategy) = map_rebase_value(config.branch_rebase.as_deref()) {
        return (strategy, PullStrategySource::BRANCH_CONFIG);
    }
    if let Some(strategy) = map_rebase_value(config.pull_rebase.as_deref()) {
        return (strategy, PullStrategySource::PULL_CONFIG);
    }
    let source = match config.pull_ff.as_deref() {
        Some("only") => PullStrategySource::PULL_CONFIG,
        _ => PullStrategySource::DEFAULT,
    };
    (PullStrategy::FF_ONLY, source)
}

pub struct PullInput {
    pub strategy: PullStrategy,
    pub source: PullStrategySource,
    pub rebase_merges: bool,
    pub upstream: Option<String>,
    pub ahead: i64,
    pub behind: i64,
    pub dirty: bool,
}

/// A dirty tree blocks a merge or rebase that has commits to bring in.
pub fn classify_pull(input: PullInput) -> PullPreflight {
    let rewrites = input.strategy != PullStrategy::FF_ONLY && input.behind > 0;
    let (routes, blockers) = if input.dirty && rewrites {
        (
            vec![PullRoute::STASH_AND_CARRY],
            vec![PullBlocker::DIRTY_NON_FAST_FORWARD],
        )
    } else {
        (Vec::new(), Vec::new())
    };
    PullPreflight {
        strategy: input.strategy,
        source: input.source,
        rebase_merges: input.rebase_merges,
        upstream: input.upstream,
        ahead: input.ahead,
        behind: input.behind,
        dirty: input.dirty,
        routes,
        blockers,
    }
}
