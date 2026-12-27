//! Which statements Explain takes.

/// A lone SELECT or WITH, leading comments aside. The engine re-checks.
pub fn is_explainable(sql: &str) -> bool {
    let mut rest = sql.trim_start();
    loop {
        if let Some(comment) = rest.strip_prefix("--") {
            let Some(end) = comment.find('\n') else { break };
            rest = comment[end..].trim_start();
        } else if let Some(comment) = rest.strip_prefix("/*") {
            let Some(end) = comment.find("*/") else { break };
            rest = comment[end + 2..].trim_start();
        } else {
            break;
        }
    }
    let word: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    let lead = word.eq_ignore_ascii_case("select") || word.eq_ignore_ascii_case("with");
    // Postgres runs every command of one query, so a second statement refuses it.
    let raw = sql.trim_end();
    let raw = raw.strip_suffix(';').unwrap_or(sql);
    lead && !raw.contains(';')
}
