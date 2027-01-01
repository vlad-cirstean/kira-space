//! The providers, and the choice of one for a repository.

use std::sync::Arc;

use kira_service::Ctx;
use kira_wire::githost;

use crate::links::Url;
use crate::{BranchLink, LinkDetail, Provider, Repo};

/// Detect from the origin remote's host.
pub const SETTING_AUTO: &str = "auto";
pub const SETTING_OFF: &str = "off";

#[derive(Default)]
pub struct Registry {
    providers: Vec<Arc<dyn Provider>>,
}

impl Registry {
    /// A second provider with the same id is a programming error.
    pub fn new(providers: Vec<Arc<dyn Provider>>) -> Self {
        for (at, provider) in providers.iter().enumerate() {
            assert!(
                providers[..at].iter().all(|p| p.id() != provider.id()),
                "githost: duplicate provider {:?}",
                provider.id()
            );
        }
        Self { providers }
    }

    pub fn get(&self, id: &str) -> Option<&Arc<dyn Provider>> {
        self.providers.iter().find(|p| p.id() == id)
    }

    /// In registration order.
    pub fn all(&self) -> &[Arc<dyn Provider>] {
        &self.providers
    }

    fn joined(&self, of: impl Fn(&dyn Provider) -> Option<String>) -> String {
        self.providers
            .iter()
            .filter_map(|p| of(p.as_ref()))
            .collect::<Vec<_>>()
            .join(" or ")
    }

    pub fn labels(&self) -> String {
        self.joined(|p| Some(p.terms().label.to_owned()))
    }

    pub fn change_request_labels(&self) -> String {
        self.joined(|p| {
            let terms = p.terms();
            Some(format!("{} {}", terms.label, terms.change_request_noun))
        })
    }

    pub fn link_labels(&self) -> String {
        self.joined(|p| {
            let terms = p.terms();
            let short = terms.change_request_short;
            Some(format!("{} {short} or issue link", terms.label))
        })
    }

    pub fn branch_link_labels(&self) -> String {
        self.joined(|p| {
            p.branch_links()?;
            let terms = p.terms();
            let short = terms.change_request_short;
            Some(format!("{} {short} or branch link", terms.label))
        })
    }

    pub fn infos(&self) -> Vec<githost::Info> {
        self.providers
            .iter()
            .map(|p| {
                let terms = p.terms();
                githost::Info {
                    id: p.id().into(),
                    label: terms.label.into(),
                    change_request: terms.change_request.into(),
                    change_request_noun: terms.change_request_noun.into(),
                    change_request_short: terms.change_request_short.into(),
                    cli: terms.cli.into(),
                }
            })
            .collect()
    }

    /// One canonical spelling of pasted link text: trimmed, one pair of angle brackets dropped,
    /// provider forms expanded, `http` upgraded, host in lower case. Pure and offline.
    pub fn normalize_link(&self, raw: &str) -> String {
        let mut text = raw.trim();
        if let Some(inner) = text.strip_prefix('<').and_then(|t| t.strip_suffix('>')) {
            text = inner.trim();
        }
        let mut text = self
            .providers
            .iter()
            .find_map(|p| p.link_forms()?.expand_link(text))
            .unwrap_or_else(|| text.to_owned());
        if let Some((scheme, rest)) = text.split_at_checked("http://".len())
            && scheme.eq_ignore_ascii_case("http://")
            && !rest.is_empty()
        {
            text = format!("https://{rest}");
        }
        let Some(rest) = text.strip_prefix("https://") else {
            return text;
        };
        let (host, tail) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
        format!("https://{}{tail}", host.to_lowercase())
    }

    /// Asks each provider in order.
    pub fn parse_link(&self, raw: &str) -> Option<githost::Link> {
        let raw = self.normalize_link(raw);
        self.providers.iter().find_map(|p| p.parse_link(&raw))
    }

    pub async fn parse_branch_link(
        &self,
        call: &Ctx,
        raw: &str,
    ) -> Option<(Arc<dyn Provider>, BranchLink)> {
        let raw = self.normalize_link(raw);
        for provider in &self.providers {
            let Some(links) = provider.branch_links() else {
                continue;
            };
            if let Some(link) = links.parse_branch_link(call, &raw).await {
                return Some((provider.clone(), link));
            }
        }
        None
    }

    pub async fn parse_change_request_link(
        &self,
        call: &Ctx,
        raw: &str,
    ) -> Option<(Arc<dyn Provider>, Repo, i64)> {
        let raw = self.normalize_link(raw);
        for provider in &self.providers {
            let Some(links) = provider.links() else {
                continue;
            };
            if let Some((repo, number)) = links.parse_change_request_link(call, &raw).await {
                return Some((provider.clone(), repo, number));
            }
        }
        None
    }

    /// Title and canonical URL of a pasted issue or change request link; `None` when the link is
    /// not one, the provider reads no details, or the host call failed.
    pub async fn link_detail(&self, call: &Ctx, raw: &str) -> Option<LinkDetail> {
        let (provider, link) = self.parse_branch_link(call, raw).await?;
        if link.number <= 0 {
            return None;
        }
        let details = provider.link_details()?;
        details
            .link_detail(call, &link.repo, link.number)
            .await
            .ok()
    }

    pub async fn is_change_request_url(&self, call: &Ctx, raw: &str) -> bool {
        let Some(url) = Url::parse(raw) else {
            return false;
        };
        for provider in &self.providers {
            if provider.is_change_request_url(call, &url).await {
                return true;
            }
        }
        false
    }

    /// The host of one repository under `setting`; off yields none.
    pub async fn resolve(
        &self,
        call: &Ctx,
        setting: &str,
        remote_url: &str,
    ) -> Option<(Arc<dyn Provider>, Repo)> {
        if setting == SETTING_OFF {
            return None;
        }
        if !setting.is_empty() && setting != SETTING_AUTO {
            if let Some(provider) = self.get(setting) {
                let repo = provider.parse_remote(remote_url)?;
                return Some((provider.clone(), repo));
            }
            tracing::warn!(
                scope = "githost",
                provider = setting,
                "unknown provider, detecting from remote"
            );
        }
        for provider in &self.providers {
            if let Some(repo) = provider.parse_remote(remote_url)
                && provider.claims(call, &repo).await
            {
                return Some((provider.clone(), repo));
            }
        }
        None
    }
}
