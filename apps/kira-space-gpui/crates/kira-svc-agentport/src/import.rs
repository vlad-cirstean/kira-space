//! Preview and apply of an import.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::sync::LazyLock;

use kira_config::{RefKind, refs};
use kira_files::Service;
use kira_messages::messages::catalog::backend::{
    CORE_AGENT_PORT_BAD_ITEM_BODY, CORE_AGENT_PORT_FIX_CONTEXT_BODY,
    CORE_AGENT_PORT_FIX_SETTINGS_BODY, CORE_AGENT_PORT_NOTE_AT_IMPORTS_BODY,
    CORE_AGENT_PORT_SKIP_CONTEXT_TOO_LARGE_BODY, CORE_AGENT_PORT_SKIP_REF_FORM_BODY,
};
use kira_messages::text::backend::{CoreAgentPortNotJSONBody, CoreAgentPortNoteEnvUnsetBody};
use kira_svc_agentcfg::context;
use kira_svc_agentcfg::error::SettingsError;
use kira_svc_agentcfg::model::Settings;
use kira_svc_agentcfg::secrets::SecretStore;
use kira_svc_agents::opencode::port::refs_to_kira;
use kira_wire::Secret;
use kira_wire::agentport::{
    ImportApplyArgs, ImportPreview, ImportPreviewArgs, PortResult, SecretSlot, Source,
};
use regex::Regex;
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use crate::classify::{Place, classify, has_secret};
use crate::claude_import::hook_events;
use crate::error::PortError;
use crate::item::{self, Op, Pending, PlanItem};
use crate::names::{from_claude_refs, sanitize};
use crate::port::{Port, Preview};
use crate::read::{Found, MAX_CONTEXT, ReadError, Top, read_if_exists, top_level};
use crate::settings_edit;
use crate::targets::{CLAUDE, ROLE_CONFIG, ROLE_CONTEXT, ROLE_MCP, ROLE_SETTINGS};

/// What an import preview keeps for its apply.
#[derive(Default)]
pub struct ImportPlan {
    items: HashMap<String, PlanItem>,
    settings_hash: String,
    context_hash: String,
}

/// A provider's string as settings text; `None` for a form the app has none for.
type RefIn = fn(&str) -> Option<String>;

/// A translated value: its settings text, the secrets it names and their literals.
pub(crate) struct Translated {
    pub(crate) text: String,
    pub(crate) slots: Vec<SecretSlot>,
    pub(crate) pending: Vec<Pending>,
}

/// One preview being built. It holds literals, so it is never printed.
pub(crate) struct Importer {
    pub(crate) current: Value,
    pub(crate) settings: Settings,
    context: String,
    saved: BTreeMap<String, String>,
    unreadable: BTreeSet<String>,
    reserved: HashMap<String, String>,
    ref_in: RefIn,
    /// Each variable an imported value names, with the fields that use it; `None` when the
    /// provider needs no probe.
    env_refs: Option<BTreeMap<String, Vec<String>>>,
    pub(crate) hook_names: BTreeSet<String>,
    /// The events a Claude-only hook may name.
    pub(crate) hook_events: Vec<String>,
    items: Vec<PlanItem>,
    sources: Vec<Source>,
    pub(crate) notes: Vec<String>,
    source: String,
}

pub(crate) fn matches(pattern: &LazyLock<Option<Regex>>, text: &str) -> bool {
    pattern
        .as_ref()
        .is_some_and(|pattern| pattern.is_match(text))
}

fn exists(path: &Path, error: ReadError) -> bool {
    match error {
        ReadError::TooLarge => true,
        ReadError::Unreadable => Service::host().stat(path).is_ok_and(|info| !info.is_dir()),
    }
}

/// `path`'s bytes, recording on `source` whether it exists and why it was not read.
fn read_source(path: &Path, max: u64, source: &mut Source) -> Option<Found> {
    match read_if_exists(path, max) {
        Ok(found) => {
            source.exists = found.is_some();
            found
        }
        Err(error) => {
            source.exists = exists(path, error);
            source.problem = error.problem(path, max);
            None
        }
    }
}

/// The wanted top-level keys of a JSON source; `None` without the file or with a problem.
pub(crate) fn read_json(
    path: &Path,
    max: u64,
    wanted: &[&str],
    source: &mut Source,
) -> Option<Top> {
    let found = read_source(path, max, source)?;
    let text = std::str::from_utf8(&found.data).ok();
    let top = text.and_then(|text| top_level(text, wanted).ok());
    if top.is_none() {
        let file = path.file_name().unwrap_or(path.as_os_str());
        let file = file.to_string_lossy();
        source.problem = CoreAgentPortNotJSONBody { file: &file }.to_string();
    }
    top
}

/// An `@` import line, which the app passes on as written.
fn has_at_import(text: &str) -> bool {
    text.lines().any(|line| {
        let rest = line.trim_start().strip_prefix('@');
        rest.is_some_and(|rest| rest.starts_with(|c: char| !c.is_ascii_whitespace()))
    })
}

impl Importer {
    /// The name `value` is sealed under: an equal saved value keeps its name, a different one
    /// under `base` takes `-2`, `-3`. An unreadable saved name is never used.
    fn assign(&mut self, base: &str, value: &str) -> (String, bool) {
        let base = sanitize(base);
        let mut name = base.clone();
        let mut next = 2;
        loop {
            if let Some(saved) = self.saved.get(&name) {
                if saved == value {
                    return (name, true);
                }
            } else if !self.unreadable.contains(&name) {
                let reserved = self
                    .reserved
                    .entry(name.clone())
                    .or_insert_with(|| value.to_owned());
                if reserved == value {
                    return (name, false);
                }
            }
            name = format!("{base}-{next}");
            next += 1;
        }
    }

    /// A native string as settings text, with references mapped and credentials sealed; else why
    /// the app cannot express it. `base` names a new secret and `field` the setting.
    pub(crate) fn value(
        &mut self,
        place: Place<'_>,
        raw: &str,
        base: &str,
        field: &str,
    ) -> Result<Translated, String> {
        let bad = || CORE_AGENT_PORT_SKIP_REF_FORM_BODY.text().to_owned();
        let saved: Vec<&str> = self.saved.keys().map(String::as_str).collect();
        let text = from_claude_refs(&(self.ref_in)(raw).ok_or_else(bad)?, &saved);
        let found = refs(&text).map_err(|_| bad())?;
        if let Some(env_refs) = &mut self.env_refs {
            for found in found.into_iter().filter(|found| found.kind == RefKind::Env) {
                let fields = env_refs.entry(found.name).or_default();
                if !fields.iter().any(|known| known == field) {
                    fields.push(field.to_owned());
                }
            }
        }
        let parts = classify(place, &text);
        let mut out = Translated {
            text: String::new(),
            slots: Vec::new(),
            pending: Vec::new(),
        };
        if !has_secret(&parts) {
            out.text = text;
            return Ok(out);
        }
        for part in parts {
            if !part.secret {
                out.text.push_str(&part.text);
                continue;
            }
            let (name, reuse) = self.assign(base, &part.text);
            out.text.push_str("${secret:");
            out.text.push_str(&name);
            out.text.push('}');
            out.slots.push(SecretSlot {
                name: name.clone(),
                field: field.to_owned(),
                reuse,
            });
            out.pending.push(Pending {
                name,
                value: part.text,
            });
        }
        Ok(out)
    }

    /// Adds an item that makes `ops`, and gives it for what the caller has to change.
    pub(crate) fn add(
        &mut self,
        id: &str,
        kind: &str,
        ops: Vec<Op>,
        slots: Vec<SecretSlot>,
        pending: Vec<Pending>,
    ) -> &mut PlanItem {
        let mut item = PlanItem::new(id, kind, &self.source);
        item.item.secrets = slots;
        item.ops = ops;
        item.pending = pending;
        item.show();
        item.resolve_state(&self.current);
        let at = self.items.len();
        self.items.push(item);
        &mut self.items[at]
    }

    pub(crate) fn skip(&mut self, id: &str, kind: &str, reason: impl Into<String>) {
        let mut item = PlanItem::new(id, kind, &self.source);
        item.item.state = item::SKIPPED.to_owned();
        item.item.reason = reason.into();
        self.items.push(item);
    }

    /// A key listed by name only.
    pub(crate) fn skip_key(&mut self, key: &str, reason: impl Into<String>) {
        self.skip(&format!("skip/{key}"), "other", reason);
    }

    /// The context file against `context.md`.
    fn context_file(&mut self, path: &Path, source: &mut Source) {
        let Some(found) = read_source(path, MAX_CONTEXT, source) else {
            return;
        };
        let text = String::from_utf8_lossy(&found.data);
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        if text.len() > context::MAX_BYTES {
            let reason = CORE_AGENT_PORT_SKIP_CONTEXT_TOO_LARGE_BODY.text();
            self.skip("context", "context", reason);
            return;
        }
        let mut item = PlanItem::new("context", "context", &self.source);
        item.item.text = text.to_owned();
        item.context = Some(text.to_owned());
        let current = self.context.trim();
        let state = if current.is_empty() {
            item::NEW
        } else if current == text {
            item::SAME
        } else {
            item.item.current = current.to_owned();
            item.item.modes = vec!["replace".to_owned(), "append".to_owned()];
            item::CONFLICT
        };
        item.item.state = state.to_owned();
        self.items.push(item);
        if has_at_import(text) {
            let note = CORE_AGENT_PORT_NOTE_AT_IMPORTS_BODY.text();
            self.notes.push(note.to_owned());
        }
    }
}

impl Port {
    /// An importer over the current settings and context, and an empty plan with their hashes.
    fn importer(&self, ref_in: RefIn) -> Result<(Importer, ImportPlan), PortError> {
        let settings = self.options.settings.view()?;
        let context = self.options.context.view();
        let refused = |text: &str| Err(PortError::BadRequest(text.to_owned()));
        if settings.problem.is_some() || !settings.editable {
            return refused(CORE_AGENT_PORT_FIX_SETTINGS_BODY.text());
        }
        if context.problem.is_some() || !context.editable {
            return refused(CORE_AGENT_PORT_FIX_CONTEXT_BODY.text());
        }
        let current = self.options.settings.settings().unwrap_or_default();
        let mut importer = Importer {
            current: serde_json::to_value(&current).map_err(failed)?,
            settings: current,
            context: context.text,
            saved: BTreeMap::new(),
            unreadable: BTreeSet::new(),
            reserved: HashMap::new(),
            ref_in,
            env_refs: None,
            hook_names: BTreeSet::new(),
            hook_events: Vec::new(),
            items: Vec::new(),
            sources: Vec::new(),
            notes: Vec::new(),
            source: String::new(),
        };
        if let Some(store) = &self.options.secrets {
            let opened = store.open().map_err(failed)?;
            importer.saved = opened
                .values
                .into_iter()
                .map(|(name, value)| (name, value.0))
                .collect();
            importer.unreadable = opened.unreadable.into_keys().collect();
        }
        let plan = ImportPlan {
            items: HashMap::new(),
            settings_hash: settings.hash,
            context_hash: context.hash,
        };
        Ok((importer, plan))
    }

    /// Reads the provider's user files and lists what an import would bring in, writing nothing.
    pub async fn import_preview(
        &self,
        cancel: &CancellationToken,
        args: &ImportPreviewArgs,
    ) -> Result<ImportPreview, PortError> {
        let unknown = || PortError::unknown_provider(&args.provider);
        let targets = self.targets(cancel, &args.provider).await;
        let targets = targets.ok_or_else(unknown)?;
        let provider = self.options.providers.get(&args.provider);
        let provider = provider.ok_or_else(unknown)?;
        let claude = args.provider == CLAUDE;
        let ref_in: RefIn = if claude {
            |text| Some(text.to_owned())
        } else {
            refs_to_kira
        };
        let (mut importer, mut plan) = self.importer(ref_in)?;
        if claude {
            importer.hook_events = hook_events(provider.as_ref());
        } else {
            importer.env_refs = Some(BTreeMap::new());
        }
        for target in &targets.files {
            let mut source = Source {
                role: target.role.to_owned(),
                path: self.display(&target.path),
                ..Source::default()
            };
            importer.source.clone_from(&source.path);
            match target.role {
                ROLE_SETTINGS => importer.claude_settings(&target.path, &mut source),
                ROLE_MCP => importer.claude_servers(&target.path, &mut source),
                ROLE_CONFIG => importer.opencode_config(&target.path, &mut source),
                ROLE_CONTEXT => importer.context_file(&target.path, &mut source),
                _ => {}
            }
            importer.sources.push(source);
        }
        self.note_unset_env(cancel, &mut importer).await;
        let items = importer
            .items
            .iter()
            .map(|item| item.item.clone())
            .collect();
        plan.items = importer
            .items
            .into_iter()
            .map(|item| (item.item.id.clone(), item))
            .collect();
        Ok(ImportPreview {
            token: self.keep(Preview::Import(Box::new(plan)))?,
            provider: args.provider.clone(),
            sources: importer.sources,
            items,
            notes: importer.notes,
        })
    }

    /// Notes each variable an imported value names that the login shell lacks: OpenCode reads it
    /// as empty, while a launch here fails resolving it.
    async fn note_unset_env(&self, cancel: &CancellationToken, importer: &mut Importer) {
        let Some(env_refs) = importer.env_refs.take().filter(|found| !found.is_empty()) else {
            return;
        };
        let names: Vec<&str> = env_refs.keys().map(String::as_str).collect();
        let set = self.env(cancel, &names).await;
        for (name, fields) in &env_refs {
            if !set.contains_key(name) {
                let note = CoreAgentPortNoteEnvUnsetBody {
                    name,
                    fields: &fields.join(", "),
                };
                importer.notes.push(note.to_string());
            }
        }
    }

    /// Writes the selected items: secrets first, then `settings.yaml` and `context.md`. A file
    /// changed since the preview is a conflict and nothing is written.
    pub async fn import_apply(
        &self,
        _cancel: &CancellationToken,
        args: &ImportApplyArgs,
    ) -> Result<PortResult, PortError> {
        let plan = self.take_import(&args.token)?;
        let bad = || PortError::BadRequest(CORE_AGENT_PORT_BAD_ITEM_BODY.text().to_owned());
        let mut chosen = Vec::new();
        let mut context = None;
        for selection in &args.items {
            let item = plan.items.get(&selection.id).ok_or_else(bad)?;
            let state = item.item.state.as_str();
            let modes = &item.item.modes;
            if state == item::SKIPPED
                || state == item::SAME
                || (!modes.is_empty() && !modes.contains(&selection.mode))
            {
                return Err(bad());
            }
            match &item.context {
                Some(text) => context = Some((text, selection.mode.as_str())),
                None => chosen.push(item),
            }
        }
        let settings = self.options.settings.view()?;
        let current = self.options.context.view();
        if settings.hash != plan.settings_hash || current.hash != plan.context_hash {
            return Err(PortError::stale());
        }
        let context = context
            .map(|(text, mode)| context_text(text, mode, &current.text))
            .transpose()?;
        let mut result = PortResult::default();
        if !chosen.is_empty() {
            let text = self.edited(&settings.text, &chosen)?;
            result.secrets = self.seal(&chosen)?;
            if let Err(error) = self.options.settings.save(&text, &settings.hash) {
                // The sealed names are new, so no other file refers to them.
                self.unseal(&result.secrets);
                return Err(match error {
                    SettingsError::Conflict => PortError::stale(),
                    error => failed(error),
                });
            }
            result.written.push(settings.path);
        }
        if let Some(text) = context {
            // A failure here keeps the saved settings and reports.
            self.options
                .context
                .save(&text, &current.hash)
                .map_err(|error| match error {
                    context::ContextError::Conflict => PortError::stale(),
                    error => failed(error),
                })?;
            result.written.push(current.path);
        }
        Ok(result)
    }

    /// `text` with the chosen items' edits, checked as the settings file.
    fn edited(&self, text: &str, chosen: &[&PlanItem]) -> Result<String, PortError> {
        let settings = self.options.settings.settings().unwrap_or_default();
        let settings = serde_json::to_value(settings).map_err(failed)?;
        let ops: Vec<&Op> = chosen.iter().flat_map(|item| &item.ops).collect();
        let text = settings_edit::edit(text, &settings, &ops).map_err(failed)?;
        self.options.settings.check(&text).map_err(|problem| {
            let why = problem.message;
            PortError::Failed(format!("agentport: edited settings.yaml is invalid: {why}"))
        })?;
        Ok(text)
    }

    /// Seals the chosen items' new credentials once per name and gives the names, sorted. A name
    /// saved since the preview is a conflict, never overwritten. A failure removes what it sealed.
    fn seal(&self, chosen: &[&PlanItem]) -> Result<Vec<String>, PortError> {
        let pending: Vec<&Pending> = chosen
            .iter()
            .flat_map(|item| {
                item.pending.iter().filter(|pending| {
                    let slots = &item.item.secrets;
                    !slots
                        .iter()
                        .any(|slot| slot.name == pending.name && slot.reuse)
                })
            })
            .collect();
        if pending.is_empty() {
            return Ok(Vec::new());
        }
        let store = self.options.secrets.as_deref();
        let store = store.ok_or(SettingsError::NoStore)?;
        let mut sealed = BTreeSet::new();
        let done = put_all(store, &pending, &mut sealed);
        let sealed: Vec<String> = sealed.into_iter().collect();
        match done {
            Ok(()) => Ok(sealed),
            Err(error) => {
                self.unseal(&sealed);
                Err(error)
            }
        }
    }

    fn unseal(&self, names: &[String]) {
        if let Some(store) = &self.options.secrets {
            for name in names {
                // The failure being reported is the one that matters.
                store.delete(name).ok();
            }
        }
    }
}

fn failed(error: impl std::fmt::Display) -> PortError {
    PortError::Failed(error.to_string())
}

/// Puts each of `pending` that has no equal saved value, recording the new names in `sealed`.
fn put_all(
    store: &dyn SecretStore,
    pending: &[&Pending],
    sealed: &mut BTreeSet<String>,
) -> Result<(), PortError> {
    let opened = store.open().map_err(failed)?;
    for pending in pending {
        if sealed.contains(&pending.name) {
            continue;
        }
        if opened.unreadable.contains_key(&pending.name) {
            return Err(PortError::stale());
        }
        match opened.values.get(&pending.name) {
            Some(saved) if saved.0 != pending.value => return Err(PortError::stale()),
            Some(_) => {}
            None => {
                let value = Secret(pending.value.clone());
                store.put(&pending.name, &value).map_err(failed)?;
                sealed.insert(pending.name.clone());
            }
        }
    }
    Ok(())
}

/// The new `context.md` for the chosen context item.
fn context_text(text: &str, mode: &str, current: &str) -> Result<String, PortError> {
    let mut out = format!("{text}\n");
    if mode == "append" && !current.trim().is_empty() {
        out = format!("{}\n\n{out}", current.trim_end_matches('\n'));
    }
    if out.len() > context::MAX_BYTES {
        let why = CORE_AGENT_PORT_SKIP_CONTEXT_TOO_LARGE_BODY.text();
        return Err(PortError::BadRequest(why.to_owned()));
    }
    Ok(out)
}
