//! The registered providers and the choice between them.

use std::sync::Arc;

use crate::error::AgentError;
use crate::provider::{Catalog, DEFAULT_PROVIDER, Provider};

pub struct Registry {
    providers: Vec<Arc<dyn Provider>>,
}

impl Registry {
    /// Registers in order. A duplicate id is a programming error and panics.
    pub fn new(providers: Vec<Arc<dyn Provider>>) -> Self {
        for (at, provider) in providers.iter().enumerate() {
            let duplicate = providers[..at].iter().any(|p| p.id() == provider.id());
            assert!(!duplicate, "harness: duplicate provider {}", provider.id());
        }
        Self { providers }
    }

    pub fn get(&self, id: &str) -> Option<Arc<dyn Provider>> {
        self.providers.iter().find(|p| p.id() == id).cloned()
    }

    pub fn ids(&self) -> Vec<&'static str> {
        self.providers.iter().map(|p| p.id()).collect()
    }

    /// Every catalog in registration order without repeats, with the default provider's default,
    /// else the first provider's.
    pub fn models(&self) -> Catalog {
        let mut out = Catalog::default();
        for provider in &self.providers {
            let catalog = provider.models();
            for alias in catalog.aliases {
                if !out.valid(&alias) {
                    out.aliases.push(alias);
                }
            }
            if out.default.is_empty() || provider.id() == DEFAULT_PROVIDER {
                out.default = catalog.default;
            }
        }
        out
    }
}

/// Resolves the provider at each call, so a settings change applies to the next one.
#[derive(Clone)]
pub struct Selector {
    registry: Arc<Registry>,
    /// Reads `agent.provider`; empty means the default.
    current: Arc<dyn Fn() -> String + Send + Sync>,
}

impl Selector {
    pub fn new(registry: Arc<Registry>, current: Arc<dyn Fn() -> String + Send + Sync>) -> Self {
        Self { registry, current }
    }

    pub fn registry(&self) -> &Registry {
        &self.registry
    }

    /// The chosen provider; an unknown id gives the default one with a warning.
    pub fn active(&self) -> Arc<dyn Provider> {
        let id = (self.current)();
        if !id.is_empty() {
            if let Some(provider) = self.registry.get(&id) {
                return provider;
            }
            tracing::warn!(
                scope = "harness",
                provider = %id,
                "agent: unknown provider, using default"
            );
        }
        match self.registry.get(DEFAULT_PROVIDER) {
            Some(provider) => provider,
            None => panic!("harness: default provider {DEFAULT_PROVIDER} is not registered"),
        }
    }

    /// The provider a stored conversation ran under; empty means the default, as rows from before
    /// providers carry.
    pub fn of(&self, id: &str) -> Result<Arc<dyn Provider>, AgentError> {
        let id = if id.is_empty() { DEFAULT_PROVIDER } else { id };
        self.registry.get(id).ok_or_else(|| {
            tracing::warn!(scope = "harness", provider = %id, "agent: provider gone");
            AgentError::provider_gone()
        })
    }
}
