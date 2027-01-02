//! A fingerprint of what the user confirmed: kind, folder, what is sent and how it runs. Only
//! compared with one this process gave out.

use kira_base::digest::sha256_hex;
use kira_wire::scriptruns::Preview;

/// Length before each field, so no two field lists share their bytes.
#[derive(Default)]
struct Fields(Vec<u8>);

impl Fields {
    fn count(&mut self, count: usize) {
        self.0.extend_from_slice(&(count as u64).to_le_bytes());
    }

    fn text(&mut self, text: &str) {
        self.count(text.len());
        self.0.extend_from_slice(text.as_bytes());
    }

    fn list(&mut self, list: &[String]) {
        self.count(list.len());
        for text in list {
            self.text(text);
        }
    }
}

/// `sent` is a smart run's full prompt. A secret's value is blank in the preview, so it is not
/// part of the hash.
pub(crate) fn plan_hash(preview: &Preview, sent: &str) -> String {
    let mut fields = Fields::default();
    let task = preview.ade.as_ref().map_or_else(String::new, |ade| {
        format!("{}/{}", ade.task_id, ade.branch_id)
    });
    for text in [
        &preview.kind,
        &preview.dir.path,
        &preview.dir.mode,
        &task,
        sent,
        &preview.model,
        &preview.timeout,
        &preview.command,
    ] {
        fields.text(text);
    }
    fields
        .0
        .extend_from_slice(&preview.max_budget_usd.to_le_bytes());
    fields.list(&preview.tools);
    fields.list(&preview.allowed_tools);
    fields.list(&preview.mcp_servers);
    fields.count(preview.env.len());
    for var in &preview.env {
        fields.text(&var.name);
        fields.text(&var.value);
    }
    sha256_hex(&fields.0)
}
