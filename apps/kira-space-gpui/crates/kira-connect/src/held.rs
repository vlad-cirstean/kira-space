//! What the dialog says about restrictions, and about a connection the upgrade closed to agents.

use gpui::{AnyElement, Context, IntoElement as _};
use kira_core::text::t;
use kira_i18n::messages::catalog::studio;
use kira_studio::connections::mcp::{maskable, queries_on, restricted};

use crate::file_dialog::FileDialog;
use crate::file_form::note;

impl FileDialog {
    /// Mask rules on a kind without masking: they are not applied, and MCP stays off.
    pub(crate) fn unmaskable_rules(&self) -> bool {
        !maskable(self.text_of(&["kind"])) && !self.rules().is_empty()
    }

    /// Why the upgrade closed this connection to agents, wholly or for queries.
    pub(crate) fn held_note(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let queries_held = self.connection_id(cx).is_some_and(|id| {
            let connections = self.connections.read(cx);
            connections.record(&id).is_some_and(|r| r.mcp_queries_held)
        });
        let (testid, body) = if self.unmaskable_rules() {
            (
                "connection-mcp-held",
                studio::PROJECT_CONNECTION_DIALOG_MCP_HELD_UNMASKED_BODY,
            )
        } else if queries_held && !queries_on(&self.form.model) {
            (
                "connection-mcp-queries-held",
                studio::PROJECT_CONNECTION_DIALOG_MCP_HELD_QUERIES_BODY,
            )
        } else {
            return None;
        };
        Some(note(testid, t(cx, body, &[])).into_any_element())
    }

    /// That the limits of a restricted connection do not reach its queries.
    pub(crate) fn unrestricted_note(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let form = &self.form.model;
        let open = maskable(self.text_of(&["kind"]))
            && self.flag_of(&["mcp", "enabled"])
            && queries_on(form)
            && restricted(form);
        open.then(|| {
            let body = studio::PROJECT_CONNECTION_DIALOG_MCP_UNRESTRICTED_BODY;
            note("connection-mcp-unrestricted", t(cx, body, &[])).into_any_element()
        })
    }
}
