use futures_util::future::BoxFuture;
use zeroize::Zeroizing;

/// What the user typed, wiped when dropped.
pub type Answer = Zeroizing<String>;

/// One prompt of git's askpass protocol. It has no `Debug`: the text can carry a typed user name.
#[derive(Clone, Default)]
pub struct Request {
    /// Filled by the [`Prompter`], which knows the repository of its operation.
    pub repo_id: String,
    /// The repository's folder name, for a prompt shown away from the repository.
    pub repo_label: String,
    pub prompt: String,
    pub masked: bool,
    /// A yes or no prompt (`SSH_ASKPASS_PROMPT=confirm`): any answer confirms.
    pub confirm: bool,
}

/// Puts one prompt to the user.
pub trait Prompter: Send + Sync {
    /// `None` for every unanswered outcome. The broker drops the future when the wait ends.
    fn ask(&self, request: Request) -> BoxFuture<'_, Option<Answer>>;
}

/// Anything but git's `Username for ...` is masked: the set of prompt shapes is open.
pub fn derive_masked(prompt: &str) -> bool {
    !prompt
        .get(.."username".len())
        .is_some_and(|start| start.eq_ignore_ascii_case("username"))
}

/// Whether the shim may be installed for one start: never over the user's `core.askPass` or an
/// inherited `GIT_ASKPASS`.
pub fn should_interpose(core_ask_pass: &str, inherited_git_ask_pass: &str) -> bool {
    core_ask_pass.is_empty() && inherited_git_ask_pass.is_empty()
}
