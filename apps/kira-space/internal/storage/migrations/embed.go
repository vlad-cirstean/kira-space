// Package migrations embeds kira.db's schema steps: 0140 is the v0.3.40 baseline, later steps
// number from 0141.
package migrations

import (
	"embed"

	"github.com/kirathecat/kira-studio/internal/sqlitex"
)

//go:embed *.sql
var files embed.FS

// names lists embedded files in their exact apply order, not directory listing order.
var names = []sqlitex.MigrationSource{
	{Version: 140, Name: "p920_baseline", File: "0140_p920_baseline.sql"},
	{Version: 141, Name: "p916_base_follow", File: "0141_p916_base_follow.sql"},
	{Version: 142, Name: "p920_drop_legacy", File: "0142_p920_drop_legacy.sql"},
	{Version: 143, Name: "p923_drop_review", File: "0143_p923_drop_review.sql"},
	{Version: 144, Name: "r1_event_session_index", File: "0144_r1_event_session_index.sql"},
	{Version: 145, Name: "p929_session_last_message", File: "0145_p929_session_last_message.sql"},
	{Version: 146, Name: "p932_drop_tracked_seen", File: "0146_p932_drop_tracked_seen.sql"},
	{Version: 147, Name: "r1_drop_cr_counts", File: "0147_r1_drop_cr_counts.sql"},
	{Version: 148, Name: "p935_cr_counts", File: "0148_p935_cr_counts.sql"},
	{Version: 149, Name: "p941_drop_review_task_writes", File: "0149_p941_drop_review_task_writes.sql"},
	{Version: 150, Name: "p943_branch_temp", File: "0150_p943_branch_temp.sql"},
	{Version: 151, Name: "p948_last_said_own", File: "0151_p948_last_said_own.sql"},
	{Version: 152, Name: "p972_mcp_held", File: "0152_p972_mcp_held.sql"},
	{Version: 153, Name: "p972_upgrade_hold", File: "0153_p972_upgrade_hold.sql"},
	{Version: 154, Name: "p992_task_status", File: "0154_p992_task_status.sql"},
	{Version: 155, Name: "p996_mail_receipt", File: "0155_p996_mail_receipt.sql"},
}

// All returns every migration in ascending version order.
func All() ([]sqlitex.Migration, error) {
	return sqlitex.LoadMigrations(files, names)
}
