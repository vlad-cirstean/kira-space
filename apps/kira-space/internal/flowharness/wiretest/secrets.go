package wiretest

import (
	"database/sql"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/agentcfg"
	"github.com/kirathecat/kira-studio/internal/secrets"
)

// AgentSecrets opens the agent credentials app stored, by name. It reads the database, which the
// test backend seals with the insecure cipher.
func AgentSecrets(t testing.TB, app *wireapp.App) map[string]string {
	t.Helper()
	var out map[string]string
	app.ReadDB(func(db *sql.DB) {
		vals, unreadable, err := secrets.NewStore(db, secrets.NewInsecure(true)).Open(secrets.ScopeAgentCredential, agentcfg.SecretOwner)
		if err != nil || len(unreadable) > 0 {
			t.Fatalf("agent secrets: %v %v", err, unreadable)
		}
		out = vals
	})
	return out
}
