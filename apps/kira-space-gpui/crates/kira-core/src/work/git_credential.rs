//! Open git credential prompts relayed by the backend. The typed secret lives only in the dialog
//! and in the answer call: never logged or persisted.

use std::fmt;

use gpui::{App, Context};
use kira_query::client;
use kira_query::hydrate::{Hydrated, hydrate};
use kira_wire::bridge::{
    GIT_CREDENTIAL_SERVICE_PENDING, GIT_CREDENTIAL_SERVICE_PROVIDE, GitCredentialPrompt,
    GitCredentialProvideArgs,
};
use kira_wire::channels::GIT_CREDENTIAL;

/// A typed secret. Debug prints no content; [`Secret::take`] moves the text out and leaves the
/// field empty.
#[derive(Default)]
pub struct Secret(String);

impl Secret {
    pub fn set(&mut self, text: String) {
        self.0 = text;
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// For a "show password" field; never for a log or a message.
    pub fn expose(&self) -> &str {
        &self.0
    }

    pub fn take(&mut self) -> String {
        std::mem::take(&mut self.0)
    }
}

impl From<String> for Secret {
    fn from(text: String) -> Self {
        Self(text)
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(..)")
    }
}

#[derive(Default)]
pub struct GitCredentials {
    prompts: Option<Hydrated<Vec<GitCredentialPrompt>>>,
}

impl GitCredentials {
    pub fn follow(&mut self, cx: &mut Context<Self>) {
        self.prompts = Some(hydrate(
            GIT_CREDENTIAL,
            GIT_CREDENTIAL_SERVICE_PENDING,
            [],
            cx,
        ));
    }

    pub fn prompts<'a>(&'a self, cx: &'a App) -> &'a [GitCredentialPrompt] {
        self.prompts
            .as_ref()
            .and_then(|p| p.state(cx).value.as_deref())
            .unwrap_or_default()
    }
}

/// Answers a prompt; `None` dismisses it. A failure needs no recovery: the relay already ended
/// the wait. The secret leaves `secret` here.
pub fn answer(request_id: &str, secret: Option<&mut Secret>, cx: &App) {
    let call = client::call(
        GIT_CREDENTIAL_SERVICE_PROVIDE,
        (GitCredentialProvideArgs {
            request_id: request_id.to_owned(),
            secret: secret.map(Secret::take),
        },),
        cx,
    );
    cx.spawn(async move |_| {
        call.wait().await.ok();
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn take_empties_the_field_and_debug_hides_it() {
        let mut secret = Secret::default();
        secret.set("hunter2".into());
        assert!(!format!("{secret:?}").contains("hunter2"));
        assert_eq!(secret.take(), "hunter2");
        assert!(secret.is_empty());
    }
}
