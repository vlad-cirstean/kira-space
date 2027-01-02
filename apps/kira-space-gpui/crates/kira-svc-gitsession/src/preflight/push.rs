use kira_wire::gitpreflight::PushPreflight;

/// The first pattern that protects `branch`. `*` matches within one segment and everything else
/// is literal; a pattern with `**` is compared as text.
pub fn match_protected_branch<'a>(branch: &str, patterns: &'a [String]) -> Option<&'a str> {
    patterns
        .iter()
        .find(|pattern| {
            if pattern.contains("**") {
                tracing::warn!(
                    scope = "gitpreflight",
                    pattern = pattern.as_str(),
                    "protected-branch pattern uses an unsupported '**' glob; matched literally"
                );
                return branch == pattern.as_str();
            }
            let mut parts = pattern.split('/');
            let mut names = branch.split('/');
            loop {
                match (names.next(), parts.next()) {
                    (None, None) => return true,
                    (Some(name), Some(part)) if segment(name.as_bytes(), part.as_bytes()) => {}
                    _ => return false,
                }
            }
        })
        .map(String::as_str)
}

/// Wildcard match of one segment with two cursors.
fn segment(text: &[u8], pattern: &[u8]) -> bool {
    let (mut at, mut in_pattern) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while at < text.len() {
        match pattern.get(in_pattern) {
            Some(&b'*') => {
                star = Some((in_pattern, at));
                in_pattern += 1;
            }
            Some(&byte) if byte == text[at] => {
                at += 1;
                in_pattern += 1;
            }
            _ => {
                let Some((star_at, matched)) = star else {
                    return false;
                };
                star = Some((star_at, matched + 1));
                in_pattern = star_at + 1;
                at = matched + 1;
            }
        }
    }
    pattern[in_pattern..].iter().all(|&b| b == b'*')
}

pub struct PushInput<'a> {
    /// The branch on the remote that the push lands on, which a forced push asks the user to type.
    pub branch: String,
    /// The tracking ref; `None` when missing or pruned, as `remote_tip`.
    pub upstream: Option<String>,
    pub ahead: i64,
    pub behind: i64,
    pub remote_tip: Option<String>,
    pub protected: &'a [String],
}

pub fn classify_push(input: PushInput<'_>) -> PushPreflight {
    PushPreflight {
        protected_by: match_protected_branch(&input.branch, input.protected).map(str::to_owned),
        would_set_upstream: input.upstream.is_none(),
        upstream: input.upstream,
        ahead: input.ahead,
        behind: input.behind,
        remote_tip: input.remote_tip,
        fast_forward: input.behind == 0,
        resolved_branch: input.branch,
    }
}
