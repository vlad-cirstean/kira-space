//! Saved secrets no file references, listed for deletion. The shared section owns the list and the
//! entry dialog.

use std::rc::Rc;

use gpui::{AppContext as _, Context, Empty, Entity, IntoElement, Render, Window};
use kira_core::text::t;
use kira_core::view::config_secrets::{
    ConfigSecrets, SecretChange, SecretList, SecretRow, SecretWrite,
};
use kira_i18n::messages::catalog::{common, workbench};
use kira_query::client::{self, Keep};
use kira_query::key::Key;
use kira_query::query::Query;
use kira_wire::bridge::{self, ApiConfigView, ApiSecretArgs, ApiSecretNameArgs};

use super::data::refresh;

pub(super) struct SecretsSection {
    config: Option<Query<ApiConfigView>>,
    entries: Option<Entity<ConfigSecrets>>,
}

impl SecretsSection {
    pub(super) fn new(cx: &mut Context<Self>) -> Self {
        let config = Key::new(bridge::API_CONFIG_SERVICE_VIEW, &[(); 0])
            .ok()
            .map(|key| Query::new(&key, Keep::WhileOpen, cx));
        if let Some(config) = &config {
            config.observe(cx).detach();
        }
        Self {
            config,
            entries: None,
        }
    }

    /// A name in both namespaces lists twice; the first one acts, the other follows once it is
    /// gone.
    fn owner_of(&self, name: &str, cx: &gpui::App) -> String {
        let view = self.config.as_ref().and_then(|q| q.state(cx).data);
        view.into_iter()
            .flat_map(|view| &view.secrets)
            .find(|s| !s.referenced && s.name == name)
            .map_or_else(|| "api".to_owned(), |s| s.owner.clone())
    }

    fn write(cx: &mut Context<Self>) -> SecretWrite {
        let section = cx.weak_entity();
        Rc::new(move |change, cx| {
            let owner_of = |name: &str, cx: &gpui::App| {
                section
                    .read_with(cx, |section, cx| section.owner_of(name, cx))
                    .unwrap_or_else(|_| "api".to_owned())
            };
            let call = match change {
                SecretChange::Set { name, mut value } => {
                    let args = ApiSecretArgs {
                        owner: owner_of(&name, cx),
                        name,
                        value: value.take(),
                    };
                    client::call(bridge::API_CONFIG_SERVICE_SET_SECRET, (args,), cx)
                }
                SecretChange::Delete { name } => {
                    let args = ApiSecretNameArgs {
                        owner: owner_of(&name, cx),
                        name,
                    };
                    client::call(bridge::API_CONFIG_SERVICE_DELETE_SECRET, (args,), cx)
                }
            };
            let cx = cx.to_async();
            Box::pin(async move {
                call.wait().await?;
                cx.update(refresh);
                Ok(())
            })
        })
    }

    fn entries(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<ConfigSecrets> {
        if let Some(entries) = &self.entries {
            return entries.clone();
        }
        let hint = t(
            cx,
            common::CONFIG_SECRETS_HINT,
            &[("ref", "${secret:name}".into())],
        );
        let title = t(
            cx,
            workbench::ENVIRONMENTS_VARIABLES_UNUSED_SECRETS_TITLE,
            &[],
        );
        let write = Self::write(cx);
        let entries = cx.new(|cx| {
            ConfigSecrets::new("api-secret", hint, write, window, cx)
                .title(title)
                .guard_discard()
        });
        self.entries = Some(entries.clone());
        entries
    }
}

impl Render for SecretsSection {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = self.config.as_ref().and_then(|q| q.state(cx).data);
        let list = view.map_or_else(SecretList::default, |view| SecretList {
            rows: view
                .secrets
                .iter()
                .filter(|s| !s.referenced)
                .map(|s| SecretRow {
                    name: s.name.clone(),
                    set: s.set,
                    referenced: false,
                })
                .collect(),
            available: view.storage.available,
            reason: view.storage.reason.clone(),
        });
        let shown = !list.rows.is_empty();
        let entries = self.entries(window, cx);
        entries.update(cx, |entries, cx| entries.show(list, cx));
        // An open entry dialog keeps its layer, so it stays drawn.
        let shown = shown || entries.read(cx).typing();
        if shown {
            entries.into_any_element()
        } else {
            Empty.into_any_element()
        }
    }
}
