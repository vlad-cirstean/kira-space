//! The settings view: the file, the secret names and what each provider would receive. References
//! show as typed; nothing is decrypted and no variable is read.

use kira_config::{FileView, RefKind};
use kira_messages::messages::catalog::backend::{
    CORE_AGENT_SETTINGS_HEADLESS_NOTE_BODY, CORE_AGENT_SETTINGS_NO_STORE_BODY,
};
use kira_messages::text::backend::CoreAgentSettingsSecretUnsetBody;
use kira_svc_agents::provider::{LaunchKind, Provider, SettingsHost};
use kira_wire::Secret;
use kira_wire::agentcfg::{EnvText, FileText, ProviderView, SecretView, View};
use kira_wire::secrets::Status;

use crate::error::SettingsError;
use crate::model::Settings;
use crate::secrets::{referenced, strings, valid_name, valid_value, views};
use crate::store::{FILE, MAX_BYTES, Store};

/// The folder's name, as the view shows it.
const FOLDER: &str = "agent";

impl Store {
    pub fn view(&self) -> Result<View, SettingsError> {
        let file = self.folder.view(FILE);
        let exists = file.is_some();
        let file = file.unwrap_or_else(|| FileView {
            file: FILE.to_owned(),
            path: self.folder.dir().join(FILE),
            editable: true,
            ..FileView::default()
        });
        let settings = self.settings();
        let saved = match &self.secrets {
            Some(store) => store.names().map_err(SettingsError::failed)?,
            None => Vec::new(),
        };
        let texts = settings.as_ref().map(strings).unwrap_or_default();
        let names = referenced(texts.iter().map(String::as_str), RefKind::Secret);
        let secrets = views(&saved, &names);
        let providers = self.provider_views(settings.as_ref(), &secrets)?;
        Ok(View {
            file: file.file,
            path: file.path.to_string_lossy().into_owned(),
            text: file.text,
            hash: file.hash,
            problem: file.problem,
            last_good: file.last_good,
            editable: file.editable,
            folder: FOLDER.to_owned(),
            exists,
            max_bytes: MAX_BYTES as i64,
            storage: self.storage(),
            secrets,
            providers,
        })
    }

    fn storage(&self) -> Status {
        match &self.secrets {
            Some(store) => store.status(),
            None => Status {
                backend: "none".to_owned(),
                reason: Some(CORE_AGENT_SETTINGS_NO_STORE_BODY.text().to_owned()),
                ..Status::default()
            },
        }
    }

    /// Saves one credential. The value is write only: no call returns it.
    pub fn set_secret(&self, name: &str, value: &Secret) -> Result<(), SettingsError> {
        if !valid_name(name) {
            return Err(SettingsError::SecretName);
        }
        if !valid_value(&value.0) {
            return Err(SettingsError::SecretValue);
        }
        let store = self.secrets.as_ref().ok_or(SettingsError::NoStore)?;
        store.put(name, value).map_err(SettingsError::failed)
    }

    /// Removes one credential; an absent name is no error.
    pub fn delete_secret(&self, name: &str) -> Result<(), SettingsError> {
        match &self.secrets {
            Some(store) => store.delete(name).map_err(SettingsError::failed),
            None => Ok(()),
        }
    }

    fn provider_views(
        &self,
        settings: Option<&Settings>,
        secrets: &[SecretView],
    ) -> Result<Vec<ProviderView>, SettingsError> {
        let mut out = Vec::new();
        for id in &self.sections {
            let Some(provider) = self.providers.get(id) else {
                continue;
            };
            if let Some(host) = provider.settings_host() {
                out.push(provider_view(provider.as_ref(), host, settings, secrets)?);
            }
        }
        Ok(out)
    }
}

/// With no settings only what Kira adds shows.
fn provider_view(
    provider: &dyn Provider,
    host: &dyn SettingsHost,
    settings: Option<&Settings>,
    secrets: &[SecretView],
) -> Result<ProviderView, SettingsError> {
    let mut view = ProviderView {
        id: provider.id().to_owned(),
        label: provider.label().to_owned(),
        kira: host.kira_adds(),
        ..ProviderView::default()
    };
    let Some(settings) = settings else {
        return Ok(view);
    };
    let input = settings
        .agent_settings(provider.id(), &|text| Ok(text.to_owned()))
        .map_err(SettingsError::Failed)?;
    let config = host
        .render_settings(&input, LaunchKind::Interactive)
        .map_err(SettingsError::failed)?;
    view.files = config
        .files
        .into_iter()
        .map(|file| FileText {
            name: file.name,
            text: String::from_utf8_lossy(&file.data).into_owned(),
        })
        .collect();
    view.env = config
        .env
        .into_iter()
        .map(|(name, value)| EnvText { name, value })
        .collect();
    view.notes = secrets
        .iter()
        .filter(|secret| secret.referenced && !secret.set)
        .map(|secret| CoreAgentSettingsSecretUnsetBody { name: &secret.name }.to_string())
        .chain(config.notes)
        .chain([CORE_AGENT_SETTINGS_HEADLESS_NOTE_BODY.text().to_owned()])
        .collect();
    Ok(view)
}
