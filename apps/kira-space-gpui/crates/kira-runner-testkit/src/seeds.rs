//! The seeds a fault test runs over, and how a failure is replayed.

use fastrand::Rng;

/// Pins one seed.
pub const SEED_ENV: &str = "KIRA_CHAOS_SEED";
/// Set to run the first [`SHORT`] seeds only.
pub const SHORT_ENV: &str = "KIRA_CHAOS_SHORT";
const FIXED: usize = 32;
const SHORT: usize = 6;

/// The pinned seed, or the fixed list cut to `limit`.
pub fn seeds(limit: usize) -> Result<Vec<u64>, String> {
    if let Ok(pinned) = std::env::var(SEED_ENV)
        && !pinned.is_empty()
    {
        let seed = pinned
            .parse()
            .map_err(|error| format!("{SEED_ENV}={pinned:?}: {error}"))?;
        return Ok(vec![seed]);
    }
    let short = std::env::var_os(SHORT_ENV).is_some_and(|set| !set.is_empty());
    let cap = if short { SHORT } else { FIXED };
    Ok((0..FIXED.min(cap).min(limit))
        .map(|i| {
            (i as u64)
                .wrapping_mul(0x9e37_79b9_7f4a_7c15)
                .wrapping_add(1)
        })
        .collect())
}

/// The seeded source every fault draws from.
pub fn rng(seed: u64) -> Rng {
    Rng::with_seed(seed)
}

/// Prints the seed of a test that panics while it lives.
pub struct Replay<'a> {
    pub test: &'a str,
    pub seed: u64,
}

impl Drop for Replay<'_> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            let Self { test, seed } = self;
            eprintln!(
                "seed={seed} replay: {SEED_ENV}={seed} sh scripts/cargo.sh test -p kira-runner-testkit {test}"
            );
        }
    }
}

/// Runs `scenario` once per seed, at most `limit` of them, and names the seed of a failure.
pub async fn each<F>(test: &str, limit: usize, mut scenario: F) -> Result<(), String>
where
    F: AsyncFnMut(u64, Rng),
{
    for seed in seeds(limit)? {
        let _replay = Replay { test, seed };
        scenario(seed, rng(seed)).await;
    }
    Ok(())
}
