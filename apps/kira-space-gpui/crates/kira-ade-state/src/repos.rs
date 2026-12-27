use kira_wire::adewire::Repo;

/// The name a configured repo goes by: its nickname, else its name; `None` for one not listed.
pub fn repo_label(repos: &[Repo], code_repo_id: &str) -> Option<String> {
    let repo = repos.iter().find(|r| r.code_repo_id == code_repo_id)?;
    [&repo.nickname, &repo.name]
        .into_iter()
        .find(|label| !label.is_empty())
        .cloned()
}
