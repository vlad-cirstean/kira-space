//! A task's links as the sections the links strip draws: main first, the task's own slots
//! leading, then related.

use std::collections::HashSet;

use kira_wire::adewire::{Artifact, ArtifactFound, LinkFace, Task};

/// The sections in draw order.
pub const CATEGORIES: [&str; 8] = [
    "changeRequest",
    "issue",
    "branch",
    "deployment",
    "docs",
    "chat",
    "design",
    "other",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    Jira,
    Host,
    Stored,
    Detected,
    /// Read out of notes: never main.
    Found,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
    /// The task's own: slots, detected rows and its change requests.
    Main,
    Related,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LinkItem {
    pub key: String,
    /// Title, else its ref; never a bare number.
    pub label: String,
    pub title: String,
    pub repo: String,
    /// Who reported it.
    pub source: String,
    pub edit_text: String,
    pub url: String,
    pub kind: String,
    pub origin: Origin,
    pub found_in: Vec<ArtifactFound>,
    /// Of a stored row.
    pub artifact_id: Option<String>,
    /// The reporting Kira session; empty for the user, a detected link or unknown.
    pub session_id: String,
    pub status: String,
    pub face: LinkFace,
    pub category: String,
    pub tier: Tier,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LinkSection {
    pub id: &'static str,
    pub main: Vec<LinkItem>,
    pub related: Vec<LinkItem>,
}

fn normal(url: &str) -> &str {
    url.trim().trim_end_matches('/')
}

fn bare_ref(text: &str) -> bool {
    text.strip_prefix(['#', '!'])
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

fn label_of(a: &Artifact) -> String {
    if !a.title.is_empty() {
        a.title.clone()
    } else if a.r#ref.is_empty() {
        a.url.clone()
    } else if bare_ref(&a.r#ref) && !a.repo.is_empty() {
        format!("{}{}", a.repo, a.r#ref)
    } else {
        a.r#ref.clone()
    }
}

/// The free text a stored row edits as: `title url`, a bare url, or title or ref.
fn edit_text_of(a: &Artifact) -> String {
    if a.url.is_empty() {
        if a.title.is_empty() {
            a.r#ref.clone()
        } else {
            a.title.clone()
        }
    } else if !a.title.is_empty() && a.title != a.url {
        format!("{} {}", a.title, a.url)
    } else {
        a.url.clone()
    }
}

fn from_artifact(a: &Artifact, tier: Tier) -> LinkItem {
    let stored = !a.id.is_empty();
    let found = a.source == "notes";
    let key = if stored {
        format!("stored:{}", a.id)
    } else if found {
        format!("found:{}", a.url)
    } else {
        format!(
            "detected:{}:{}:{}:{}:{}",
            a.kind, a.url, a.r#ref, a.title, a.repo
        )
    };
    let label = label_of(a);
    LinkItem {
        key,
        title: if a.title.is_empty() {
            label.clone()
        } else {
            a.title.clone()
        },
        label,
        repo: a.repo.clone(),
        source: a.source.clone(),
        edit_text: if stored {
            edit_text_of(a)
        } else {
            a.title.clone()
        },
        url: a.url.clone(),
        kind: a.kind.clone(),
        origin: if stored {
            Origin::Stored
        } else if found {
            Origin::Found
        } else {
            Origin::Detected
        },
        found_in: if found {
            a.found_in.clone()
        } else {
            Vec::new()
        },
        artifact_id: stored.then(|| a.id.clone()),
        session_id: a.session_id.clone(),
        status: a.status.clone(),
        face: a.face.clone(),
        category: a.category.clone(),
        tier,
    }
}

fn tier_of(a: &Artifact, own: &HashSet<&str>) -> Tier {
    if a.source == "notes" {
        Tier::Related
    } else if a.id.is_empty() || (!a.url.is_empty() && own.contains(normal(&a.url))) {
        Tier::Main
    } else {
        Tier::Related
    }
}

/// The host-link slot: borrows face, category, title and status from the artifact on its URL,
/// else reads the task's host link.
fn host_slot(task: &Task, found: Option<&Artifact>) -> LinkItem {
    let url = &task.host_url;
    let link = task.host_link.as_ref();
    let reference = link.map_or("", |l| &l.r#ref);
    let kind = link.map(|l| l.kind.clone());
    if let Some(artifact) = found {
        let item = from_artifact(artifact, Tier::Main);
        return LinkItem {
            key: "host".to_string(),
            kind: kind.unwrap_or(item.kind.clone()),
            edit_text: url.clone(),
            origin: Origin::Host,
            source: "host".to_string(),
            session_id: String::new(),
            artifact_id: None,
            found_in: Vec::new(),
            ..item
        };
    }
    let kind = kind.unwrap_or_else(|| "link".to_string());
    let label = if reference.is_empty() {
        url.clone()
    } else {
        reference.to_string()
    };
    LinkItem {
        key: "host".to_string(),
        label: label.clone(),
        title: label.clone(),
        repo: String::new(),
        source: "host".to_string(),
        edit_text: url.clone(),
        url: url.clone(),
        category: match kind.as_str() {
            "changeRequest" => "changeRequest",
            "issue" => "issue",
            _ => "other",
        }
        .to_string(),
        kind,
        origin: Origin::Host,
        found_in: Vec::new(),
        artifact_id: None,
        session_id: String::new(),
        status: String::new(),
        face: LinkFace {
            primary: label,
            mono: !reference.is_empty(),
            ..LinkFace::default()
        },
        tier: Tier::Main,
    }
}

/// `own_urls` are the task's change requests, which are main even when stored.
pub fn link_sections(task: &Task, artifacts: &[Artifact], own_urls: &[String]) -> Vec<LinkSection> {
    let mut main = Vec::new();
    let jira = task.jira.as_ref();
    if let Some(jira) = jira {
        main.push(LinkItem {
            key: "jira".to_string(),
            label: jira.key.clone(),
            title: jira.key.clone(),
            repo: String::new(),
            source: "jira".to_string(),
            edit_text: if jira.url.is_empty() {
                jira.key.clone()
            } else {
                jira.url.clone()
            },
            url: jira.url.clone(),
            kind: "issue".to_string(),
            origin: Origin::Jira,
            found_in: Vec::new(),
            artifact_id: None,
            session_id: String::new(),
            status: String::new(),
            face: jira.face.clone(),
            category: "issue".to_string(),
            tier: Tier::Main,
        });
    }
    if !task.host_url.is_empty() {
        let target = normal(&task.host_url);
        let found = artifacts
            .iter()
            .find(|a| !a.url.is_empty() && normal(&a.url) == target);
        main.push(host_slot(task, found));
    }
    let mut seen: HashSet<String> = main
        .iter()
        .map(|m| normal(&m.url).to_string())
        .filter(|url| !url.is_empty())
        .collect();
    let own: HashSet<&str> = own_urls
        .iter()
        .map(|url| normal(url))
        .filter(|url| !url.is_empty())
        .collect();
    let mut rest = Vec::new();
    for a in artifacts {
        if !a.url.is_empty() && seen.contains(normal(&a.url)) {
            continue;
        }
        // A detected row for the Jira key the task already shows.
        if a.kind == "issue" && jira.is_some_and(|j| a.title == j.key || a.r#ref == j.key) {
            continue;
        }
        if !a.url.is_empty() {
            seen.insert(normal(&a.url).to_string());
        }
        let item = from_artifact(a, tier_of(a, &own));
        match item.tier {
            Tier::Main => main.push(item),
            Tier::Related => rest.push(item),
        }
    }
    main.extend(rest);
    CATEGORIES
        .iter()
        .filter_map(|id| {
            let (of_main, related): (Vec<LinkItem>, Vec<LinkItem>) = main
                .iter()
                .filter(|item| item.category == *id)
                .cloned()
                .partition(|item| item.tier == Tier::Main);
            (!of_main.is_empty() || !related.is_empty()).then_some(LinkSection {
                id,
                main: of_main,
                related,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use kira_wire::adewire::TaskJira;
    use kira_wire::githost::Link;

    use super::*;

    fn art(kind: &str, id: &str, title: &str, url: &str) -> Artifact {
        let category = match kind {
            "doc" => "docs",
            "link" => "other",
            other => other,
        };
        Artifact {
            kind: kind.into(),
            id: id.into(),
            title: title.into(),
            url: url.into(),
            source: "user".into(),
            category: category.into(),
            ..Artifact::default()
        }
    }

    fn labels(sections: &[LinkSection], id: &str, tier: Tier) -> Vec<String> {
        sections
            .iter()
            .filter(|s| s.id == id)
            .flat_map(|s| match tier {
                Tier::Main => &s.main,
                Tier::Related => &s.related,
            })
            .map(|i| i.label.clone())
            .collect()
    }

    fn user_cr() -> Artifact {
        art("changeRequest", "u", "user CR", "https://h.test/pr/1")
    }

    #[test]
    fn a_stored_row_on_an_own_url_is_main() {
        let agent = art("changeRequest", "g", "agent CR", "https://h.test/pr/5");
        let rows = [user_cr(), agent];
        let own = ["https://h.test/pr/5/".to_string()];
        let sections = link_sections(&Task::default(), &rows, &own);
        assert_eq!(labels(&sections, "changeRequest", Tier::Main), ["agent CR"]);
        assert_eq!(
            labels(&sections, "changeRequest", Tier::Related),
            ["user CR"]
        );
        let none = link_sections(&Task::default(), &rows, &[]);
        assert_eq!(
            labels(&none, "changeRequest", Tier::Related),
            ["user CR", "agent CR"]
        );
    }

    #[test]
    fn the_jira_slot_leads_and_hides_its_own_detected_row() {
        let task = Task {
            jira: Some(TaskJira {
                key: "PAY-1".into(),
                url: "https://j.test/browse/PAY-1".into(),
                ..TaskJira::default()
            }),
            ..Task::default()
        };
        let detected = |key: &str, url: &str| Artifact {
            r#ref: key.into(),
            ..art("issue", "", key, url)
        };
        let rows = [
            art("issue", "s", "PAY-2", "https://j.test/browse/PAY-2"),
            detected("NEW-5", "https://j.test/browse/NEW-5"),
            detected("PAY-1", "https://j.test/other/PAY-1"),
        ];
        let sections = link_sections(&task, &rows, &[]);
        assert_eq!(labels(&sections, "issue", Tier::Main), ["PAY-1", "NEW-5"]);
        assert_eq!(labels(&sections, "issue", Tier::Related), ["PAY-2"]);
    }

    #[test]
    fn the_host_slot_borrows_from_its_artifact_and_shows_once() {
        let task = Task {
            host_url: "https://h.test/pr/9".into(),
            host_link: Some(Link {
                kind: "changeRequest".into(),
                r#ref: "repo!9".into(),
                ..Link::default()
            }),
            ..Task::default()
        };
        let detected = Artifact {
            status: "merged".into(),
            source: "host".into(),
            face: LinkFace {
                secondary: "#9".into(),
                ..LinkFace::default()
            },
            ..art(
                "changeRequest",
                "",
                "Fix retry backoff",
                "https://h.test/pr/9/",
            )
        };
        let sections = link_sections(&task, &[detected], &[]);
        let main = &sections[0].main;
        assert_eq!(main.len(), 1);
        assert_eq!(main[0].origin, Origin::Host);
        assert_eq!(main[0].status, "merged");
        assert_eq!(main[0].face.secondary, "#9");
        let before_load = link_sections(&task, &[], &[]);
        assert_eq!(before_load[0].main[0].label, "repo!9");
        assert_eq!(before_load[0].main[0].face.primary, "repo!9");
    }

    #[test]
    fn found_links_are_related_and_sections_follow_the_draw_order() {
        let found = Artifact {
            source: "notes".into(),
            ..art("changeRequest", "", "api!21", "https://h.test/pr/21")
        };
        let design = Artifact {
            category: "design".into(),
            ..art("doc", "f", "Figma", "")
        };
        let rows = [design, user_cr(), found.clone()];
        let sections = link_sections(&Task::default(), &rows, &[]);
        let ids: Vec<&str> = sections.iter().map(|s| s.id).collect();
        assert_eq!(ids, ["changeRequest", "design"]);
        assert_eq!(
            labels(&sections, "changeRequest", Tier::Related),
            ["user CR", "api!21"]
        );
        let slot = Task {
            host_url: "https://h.test/pr/21".into(),
            ..Task::default()
        };
        let under_slot = link_sections(&slot, &[found], &[]);
        assert!(under_slot.iter().all(|s| s.related.is_empty()));
    }

    #[test]
    fn detected_rows_are_main_and_found_rows_never_are() {
        let detected = |kind: &str, title: &str| Artifact {
            source: "git".into(),
            ..art(kind, "", title, "")
        };
        let found = Artifact {
            source: "notes".into(),
            found_in: vec![Default::default()],
            ..art("doc", "", "Spec", "https://d.test/spec")
        };
        let rows = [
            detected("branch", "feat/x"),
            detected("deployment", "prod"),
            art("doc", "d", "Doc", ""),
            found,
        ];
        let sections = link_sections(&Task::default(), &rows, &[]);
        assert_eq!(labels(&sections, "branch", Tier::Main), ["feat/x"]);
        assert_eq!(labels(&sections, "deployment", Tier::Main), ["prod"]);
        assert!(labels(&sections, "docs", Tier::Main).is_empty());
        assert_eq!(labels(&sections, "docs", Tier::Related), ["Doc", "Spec"]);
        let spec = &sections.iter().find(|s| s.id == "docs").unwrap().related[1];
        assert_eq!(spec.origin, Origin::Found);
        assert_eq!(spec.found_in.len(), 1);
    }
}
