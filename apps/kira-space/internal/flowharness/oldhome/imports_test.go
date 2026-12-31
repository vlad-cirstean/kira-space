package oldhome_test

import (
	"testing"

	"github.com/kirathecat/kira-studio/internal/layeringtest"
)

// The package reads what any backend wrote, so it must not depend on the Go app.
func TestImportsNothingOfTheApp(t *testing.T) {
	const own = "apps/kira-space/internal/"
	layeringtest.RunOnly(t, "github.com/kirathecat/kira-studio/", own+"flowharness/oldhome", []string{
		own + "flowharness/rig", own + "flowharness/wiretypes/...", own + "flowharness/servers/...", "internal/sidecar/...",
		"internal/wirereport", own + "page/wire", own + "gitwire",
		"internal/sqlitex",
		// The rig's own helpers and the fake agent.
		"internal/fileservice", "internal/flowtest", "internal/fswatch", "internal/procgroup",
		"internal/testx", "internal/flowtest/fakeagent", "internal/agentmcp", "internal/harness",
		"internal/llmprompts", "internal/loginshell", "internal/mcpcall", "internal/mcphttp",
		"internal/runoutcome", "internal/tokenauth", "internal/toolexec", "internal/appevent",
		"internal/appstorage", "internal/boundmethods", "internal/ids", "internal/ipcerr",
		"internal/jsonx", "internal/kiraschema", "internal/lenframe", "internal/sqlb",
		"packages/theme/src/i18n",
	})
}
