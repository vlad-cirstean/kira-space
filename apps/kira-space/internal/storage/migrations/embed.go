// Package migrations embeds kira.db's schema steps: 0090 is the v0.3.1 baseline, later steps number
// from 0091.
package migrations

import (
	"embed"

	"github.com/kirathecat/kira-studio/internal/sqlitex"
)

//go:embed *.sql
var files embed.FS

// names lists embedded files in their exact apply order, not directory listing order.
var names = []sqlitex.MigrationSource{
	{Version: 90, Name: "p557_baseline", File: "0090_p557_baseline.sql"},
	{Version: 91, Name: "p557_drop_legacy", File: "0091_p557_drop_legacy.sql"},
	{Version: 92, Name: "p569_proof_image_view", File: "0092_p569_proof_image_view.sql"},
	{Version: 93, Name: "p571_orchestrator", File: "0093_p571_orchestrator.sql"},
	{Version: 94, Name: "p583_adopted", File: "0094_p583_adopted.sql"},
	{Version: 95, Name: "p593_explain_threshold", File: "0095_p593_explain_threshold.sql"},
	{Version: 96, Name: "p595_api_default", File: "0096_p595_api_default.sql"},
	{Version: 97, Name: "p603_kube_mcp_access", File: "0097_p603_kube_mcp_access.sql"},
	{Version: 98, Name: "p610_session_unseen", File: "0098_p610_session_unseen.sql"},
	{Version: 99, Name: "p620_lease_queues", File: "0099_p620_lease_queues.sql"},
	{Version: 100, Name: "p622_ade_runs_latest", File: "0100_p622_ade_runs_latest.sql"},
	{Version: 101, Name: "p643_task_files", File: "0101_p643_task_files.sql"},
	{Version: 102, Name: "p643_proof_step_key", File: "0102_p643_proof_step_key.sql"},
	{Version: 103, Name: "p701_session_restore", File: "0103_p701_session_restore.sql"},
	{Version: 104, Name: "p706_change_request_merge", File: "0104_p706_change_request_merge.sql"},
	{Version: 105, Name: "p717_kube_mcp_review", File: "0105_p717_kube_mcp_review.sql"},
	{Version: 106, Name: "p731_found_link_dismissals", File: "0106_p731_found_link_dismissals.sql"},
	{Version: 107, Name: "p751_drop_host_view_windows", File: "0107_p751_drop_host_view_windows.sql"},
	{Version: 108, Name: "p751_drop_issue_tracker", File: "0108_p751_drop_issue_tracker.sql"},
	{Version: 109, Name: "p757_merged_tip", File: "0109_p757_merged_tip.sql"},
	{Version: 110, Name: "p759_drop_proof_seen", File: "0110_p759_drop_proof_seen.sql"},
	{Version: 111, Name: "p760_drop_kibana", File: "0111_p760_drop_kibana.sql"},
	{Version: 112, Name: "p764_color_slots_10", File: "0112_p764_color_slots_10.sql"},
	{Version: 113, Name: "p766_status_colours", File: "0113_p766_status_colours.sql"},
	{Version: 114, Name: "p767_legacy_colours", File: "0114_p767_legacy_colours.sql"},
	{Version: 115, Name: "p769_kube_exec_levels", File: "0115_p769_kube_exec_levels.sql"},
	{Version: 116, Name: "p771_exec_rules", File: "0116_p771_exec_rules.sql"},
	{Version: 117, Name: "p773_drop_kube_api", File: "0117_p773_drop_kube_api.sql"},
	{Version: 118, Name: "p777_drop_lease_queues", File: "0118_p777_drop_lease_queues.sql"},
	{Version: 119, Name: "p781_drop_timeline_pane", File: "0119_p781_drop_timeline_pane.sql"},
	{Version: 120, Name: "p782_drop_cookies_pane", File: "0120_p782_drop_cookies_pane.sql"},
	{Version: 121, Name: "p794_proof_markdown_view", File: "0121_p794_proof_markdown_view.sql"},
	{Version: 122, Name: "p803_drop_js_scripts", File: "0122_p803_drop_js_scripts.sql"},
	{Version: 123, Name: "p823_handover_draft_target", File: "0123_p823_handover_draft_target.sql"},
	{Version: 124, Name: "p842_runner_sessions", File: "0124_p842_runner_sessions.sql"},
	{Version: 125, Name: "p842_hosts", File: "0125_p842_hosts.sql"},
	{Version: 126, Name: "p842_runner_grants", File: "0126_p842_runner_grants.sql"},
	{Version: 127, Name: "p842_host_git_ops", File: "0127_p842_host_git_ops.sql"},
	{Version: 128, Name: "p862_environments", File: "0128_p862_environments.sql"},
	{Version: 129, Name: "p872_script_finish", File: "0129_p872_script_finish.sql"},
	{Version: 130, Name: "p886_task_events", File: "0130_p886_task_events.sql"},
	{Version: 131, Name: "p886_one_task_kind", File: "0131_p886_one_task_kind.sql"},
	{Version: 132, Name: "p888_orchestrator", File: "0132_p888_orchestrator.sql"},
	{Version: 133, Name: "p889_status_text", File: "0133_p889_status_text.sql"},
	{Version: 134, Name: "p889_done", File: "0134_p889_done.sql"},
	{Version: 135, Name: "p889_engine", File: "0135_p889_engine.sql"},
	{Version: 136, Name: "p891_session_model", File: "0136_p891_session_model.sql"},
	{Version: 137, Name: "p905_task_sandbox", File: "0137_p905_task_sandbox.sql"},
	{Version: 138, Name: "p910_task_network", File: "0138_p910_task_network.sql"},
	{Version: 139, Name: "p907_base_inferred", File: "0139_p907_base_inferred.sql"},
	{Version: 140, Name: "p912_session_last_tool", File: "0140_p912_session_last_tool.sql"},
	{Version: 141, Name: "p916_base_follow", File: "0141_p916_base_follow.sql"},
}

// All returns every migration in ascending version order.
func All() ([]sqlitex.Migration, error) {
	return sqlitex.LoadMigrations(files, names)
}
