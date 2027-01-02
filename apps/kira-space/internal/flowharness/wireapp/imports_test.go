package wireapp_test

import (
	"testing"

	"github.com/kirathecat/kira-studio/internal/layeringtest"
)

// The wire harness must not reach the app's code: a test through it runs the backend as a program,
// so the same test can run against another one.
func TestImportsNothingOfTheApp(t *testing.T) {
	const own = "apps/kira-space/internal/"
	layeringtest.RunOnly(t, "github.com/kirathecat/kira-studio/", own+"flowharness/wireapp", []string{
		own + "flowharness/fakeaz", own + "flowharness/rig", own + "flowharness/servers/...", own + "flowharness/wireapp/...",
		own + "flowharness/wiretypes/...", own + "flowharness/wirestream/...",
		own + "page/wire", own + "flowharness/gitwire",
		"internal/sidecar/...", "internal/wirereport",
		// What the sidecar protocol's own types come from.
		"internal/appevent", "internal/appstorage", "internal/boundmethods", "internal/ids",
		"internal/ipcerr", "internal/jsonx", "internal/kiraschema", "internal/lenframe",
		"internal/sqlb", "internal/sqlitex", "packages/theme/src/i18n",
		// The rig's helpers.
		"internal/fileservice", "internal/flowtest", "internal/fswatch", "internal/procgroup",
		"internal/testx",
		// The fake agent, which speaks to the app's MCP server as the real CLI would.
		"internal/flowtest/fakeagent", "internal/agentmcp", "internal/harness", "internal/llmprompts",
		"internal/loginshell", "internal/mcpcall", "internal/mcphttp", "internal/runoutcome",
		"internal/tokenauth", "internal/toolexec",
	})
}
