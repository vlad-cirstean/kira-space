// Package areas is the one assignment of the backend's files to areas, shared by coremap and the
// block guard.
package areas

import (
	"path"
	"slices"
	"strings"
)

const (
	ModulePath = "github.com/kirathecat/kira-studio/"
	AppPrefix  = "apps/kira-space/internal/"

	Testing = "testing"
	Util    = "util"
	Wiring  = "wiring"
	Storage = "storage"
)

// BlockAreas stay in Go.
var BlockAreas = []string{"studio", "api", "agentapi", "mcpexec"}

// table is the one assignment of packages to areas. A package takes the longest matching
// prefix. "@" stands for apps/kira-space/internal/. A package that matches nothing is an error.
var table = map[string]string{
	"studio":   "@adapterhost @adapters @connections @connfiles @datagrip @enginecache @mask @maskreview @maskrules @page @queryplan @tableref @tree @preconnect @block @blockcore @reveal",
	"api":      "@httpclient @grpcclient @apifiles @postman @environments",
	"agentapi": "@agentapi @apiaccess @keptvars",
	"mcpexec":  "@dbmcp @execcmd @execrules @dbaudit @prepared",
	"ade":      "@ade @adeflow @bridge/adewire @taskfiles @repocfg @livework @agentnotify @sessionrestore @crsnap internal/llmprompts",
	"proof":    "@proof",
	"harness": "internal/harness internal/agentcfg internal/agentctx internal/agentmcp internal/agentport internal/agentsandbox @agentusage " +
		"internal/mcphttp internal/mcpcall internal/mcpauth @mcpauth internal/runoutcome",
	"git":        "@gitaskpass @gitclient @gitcred @gitops @gitpath @gitpreflight @gitprepare @gitreview @gitrpc @gitsearch @gitsession @gitstore @gitwire @graphplane @reporoot internal/gitremote",
	"githost":    "@githost",
	"runner":     "internal/runner @agentrunner @hosts apps/kira-space/cmd/kira-runner",
	"docker":     "internal/docker",
	"terminal":   "internal/terminal internal/ptyfile internal/termtext internal/drainread",
	"phone":      "@mobileweb @mobileterm @lannet internal/pairing",
	"scripts":    "internal/scripts internal/scriptruns",
	"configsync": "@configsync",
	Storage:      "@storage @datastore @oplog internal/kiraschema internal/sqlitex internal/sqlb internal/appstorage internal/appsettings",
	"files": "internal/fileservice internal/fswatch internal/configfs internal/filelock internal/embedded " +
		"@filesearch @codeworkspace @openedfiles @filehandlers @filetypes @editorlaunch",
	"process": "internal/procgroup internal/procroots internal/toolexec internal/loginshell internal/linewriter @cliprobe",
	"os": "internal/shell internal/windowsvc internal/keepawake internal/metrics internal/imageclip @imageclip internal/startupfail " +
		"internal/secrets internal/appupdate internal/releaseline internal/logging internal/desknotify @localauth internal/localsock",
	"approve": "internal/approvals internal/prompts internal/notify",
	Wiring: "@bridge @doorwire apps/kira-space/cmd/kira-data @appwire @appboot @appcore @buildinfo @config internal/sidecar internal/wireschema internal/boundmethods " +
		"internal/appevent internal/kirapaths apps/kira-space/cmd/kira-backend apps/kira-space/cmd/genwire apps/kira-space/frontend",
	Testing: "@doorwire/doorpeer @flowharness @flows @ipcfixture @testseam internal/flowtest internal/testx internal/conventiontest internal/layeringtest " +
		"apps/kira-space/cmd/wirerecord apps/kira-space/tools @adapters/testsupport internal/runner/runnertest " +
		"internal/agentsandbox/sandboxtest internal/scripts/scriptstest @repocfg/repocfgtest @apifiles/apifilestest scripts " +
		"internal/llmprompts/cmd internal/sidecar/client internal/wirereport",
	Util: "internal/ids internal/ipcerr internal/jsonx internal/kiratime internal/bytelru internal/lenframe internal/credshape " +
		"internal/palette internal/redact @clisetup internal/textloss internal/tokenauth packages/theme/src/i18n @door",
}

// exactAreas hold packages a prefix must not reach: the app's internal root holds only a layering
// test.
var exactAreas = map[string]string{"apps/kira-space/internal": Testing}

// Three folders hold one file per area, so their files are assigned one by one.
var bridgeFiles = map[string]string{
	"ade": "adetask adetask_files adetask_review_sync adetask_review_working adetask_validate agentnotify agentsessions reviewagent " +
		"llmprompts repoconfig sessionrestore work windowlaunch capture",
	"harness":  "agent agentcontext agentport agentsettings agentusage",
	"api":      "apiconfig apidata collections environments grpc grpchistory http responsehistory variables",
	"studio":   "connectionconfig connections console datagrip filters maskreview maskrules queries schema tree studio_events studio_stream",
	"mcpexec":  "dbmcp dbmcp_api dbmcp_exec dbmcp_tables prepared",
	"agentapi": "keptvars",
	"approve":  "approvals prompts",
	"git":      "gitcredential gitgraph gitservice gitservice_graph gitservice_review gitservice_writes gitwindows",
	"githost":  "clitools githost",
	"files":    "codeworkspace openedfiles filehandlers files",
	"scripts":  "customscripts scriptruns",
	"docker":   "docker",
	"terminal": "terminal",
	"phone":    "mobile mobilenet mobilewrite",
	"proof":    "proof proofclip proofshots",
	"runner":   "hosts",
	"os":       "keepawake lifecycle update windows link browser",

	"configsync": "configsync",
	Storage:      "settings layout tabs ops",
}

var repoFiles = map[string]string{
	"ade": "ade_sqlb adeartifact adefacts adehandover adelogs aderepoconfig adereview adesessions adesessionsandbox adetask " +
		"adetaskevent taskfiles trackeditems instant detailscache adesessions_plans adetask_plans",
	"api": "collections environments grpc_history history response_history variablerows variables " +
		"history_bytes_index secret_scope",
	"studio": "block connections filter_history maskkeys maskreview maskrules metadata_cache " +
		"saved_queries saved_queries_plans",
	"mcpexec": "dbaudit",
	"githost": "githostchangerequests githostchangerequests_plans",
	"docker":  "docker_restore",
	"files":   "coderepos filehandlerprevious",
	"runner":  "hostgitops runnergrants runnersessions",
	"phone":   "mobiledevices mobiletrustednetwork",
	"proof":   "proof proofcache proofshotlocation",
	"scripts": "scriptruns_plans",
}

var modelFiles = map[string]string{
	"ade":     "adeartifact adehandover adesession adetask adetaskevent taskfile trackeditem",
	"studio":  "connection console cursor definition maskrule mutations objectstore queries resolvedconnection schema tree treefilter uriescape strict textlen",
	"api":     "collections grpc responsehistory variables",
	"mcpexec": "dbaudit",
	"githost": "githostchangerequest",
	"git":     "gitreposettings",
	"phone":   "mobiledevice mobilenetwork",
	"files":   "coderepos",
	"scripts": "scriptref",
}

// IsBlock reports whether an area stays in Go.
func IsBlock(area string) bool { return slices.Contains(BlockAreas, area) }

// Mixed reports whether a folder, relative to the module, holds files of several areas.
func Mixed(dir string) bool {
	switch dir {
	case AppPrefix + "bridge", AppPrefix + "storage/repos", AppPrefix + "storage/model":
		return true
	}
	return false
}

type Map struct {
	prefixes                 map[string]string
	bridge, repos, modelData map[string]string
}

func New() *Map {
	m := &Map{prefixes: map[string]string{}, bridge: byName(bridgeFiles), repos: byName(repoFiles), modelData: byName(modelFiles)}
	for area, list := range table {
		for _, p := range strings.Fields(list) {
			m.prefixes[strings.Replace(p, "@", AppPrefix, 1)] = area
		}
	}
	return m
}

func byName(table map[string]string) map[string]string {
	out := map[string]string{}
	for area, list := range table {
		for _, name := range strings.Fields(list) {
			out[name] = area
		}
	}
	return out
}

// Pkg returns the area of a package path relative to the module, or "" when none matches.
func (m *Map) Pkg(rel string) string {
	rel = strings.TrimPrefix(rel, ModulePath)
	if a := exactAreas[rel]; a != "" {
		return a
	}
	for p := rel; p != "." && p != "/"; p = path.Dir(p) {
		if a := m.prefixes[p]; a != "" {
			return a
		}
	}
	return ""
}

// File returns the area of a .go file given by its path relative to the module root.
func (m *Map) File(rel string) string {
	dir, name := path.Split(rel)
	dir, name = strings.TrimSuffix(dir, "/"), strings.TrimSuffix(name, ".go")
	switch dir {
	case AppPrefix + "bridge":
		return orElse(m.bridge[name], Wiring)
	case AppPrefix + "storage/repos":
		return orElse(m.repos[name], Storage)
	case AppPrefix + "storage/model":
		return orElse(m.modelData[name], Storage)
	}
	return m.Pkg(dir)
}

func orElse(a, b string) string {
	if a != "" {
		return a
	}
	return b
}

// Doors are the packages of the only calls out of and into the block.
var Doors = []string{AppPrefix + "door", AppPrefix + "door/in", AppPrefix + "door/out"}

// Generator writes the doors' Rust types, so it stays with them.
const Generator = "apps/kira-space/cmd/genwire"

// Program are the packages of the block's program around the block: the entry point, the doors over
// its pipe and its data file.
var Program = []string{"apps/kira-space/cmd/kira-data", AppPrefix + "doorwire", AppPrefix + "datastore"}

// Stays reports a package outside the block that outlives the Go core.
func Stays(pkg string) bool {
	return Helpers[pkg] != "" || slices.Contains(Doors, pkg) || slices.Contains(Program, pkg) || pkg == Generator
}

// Shared are the files of a mixed folder that both sides use, each with why. They import only
// helpers and stay when the core's files go.
var Shared = map[string]string{
	AppPrefix + "bridge/stream.go":              "the renderer connection the engine stream and git graph read",
	AppPrefix + "storage/model/textlen.go":      "text length as the renderer counts it",
	AppPrefix + "storage/model/validation.go":   "validation error and shared bounds of stored records",
	AppPrefix + "storage/repos/helpers.go":      "row scan and value helpers",
	AppPrefix + "storage/repos/instant.go":      "time column format",
	AppPrefix + "storage/repos/runnergrants.go": "one grant table, one value per side",
}

// Composition are the folders outside the block that may import it, each with the block folders it
// may name; nil means all of them. Test support is not listed: the guard does not read it.
var Composition = map[string][]string{
	AppPrefix + "appwire": composed,
	AppPrefix + "appboot": composed,
	// The block in its own program.
	"apps/kira-space/cmd/kira-data": composed,
	// The channel table and the writer of the doors' Rust types.
	AppPrefix + "bridge/channeltypes": {AppPrefix + "bridge", AppPrefix + "storage/model"},
	Generator:                         nil,
}

var composed = []string{AppPrefix + "block", AppPrefix + "blockcore", AppPrefix + "bridge"}

// Naming lets a file outside the block use the types and constants of block folders.
type Naming struct {
	Dirs []string
	Why  string
}

const execSettings = "the settings method sends the exec rule types; a copy would rename wire types"

var execFolders = []string{AppPrefix + "execrules", AppPrefix + "execcmd"}

// CoreMayName are the files outside the block that name its types.
var CoreMayName = map[string]Naming{
	AppPrefix + "storage/model/dbsettings.go": {execFolders, execSettings},
	AppPrefix + "storage/model/settings.go":   {execFolders, execSettings},
	AppPrefix + "storage/repos/settings.go":   {execFolders, execSettings},
}

// Helpers are the packages outside the block that it may import, each with why. A helper imports
// only helpers. The block's own files of storage/model and storage/repos move with it.
var Helpers = map[string]string{
	AppPrefix + "buildinfo": "version of the program",
	AppPrefix + "clisetup":  "steps to set up a driven CLI",
	AppPrefix + "cliprobe":  "finds a driven CLI",
	AppPrefix + "config":    "environment switches",
	AppPrefix + "gitpath":   "path of the git binary",
	AppPrefix + "mcpauth":   "token check of an MCP server",

	"internal/appevent":    "push event emitter",
	"internal/appstorage":  "database open and migrate",
	"internal/bytelru":     "byte-bounded cache",
	"internal/configfs":    "file-backed records",
	"internal/credshape":   "credential patterns to redact",
	"internal/drainread":   "bounded read of a child",
	"internal/embedded":    "on and off switch of a server behind a setting",
	"internal/filelock":    "file locks",
	"internal/fileservice": "file access",
	"internal/fswatch":     "file watching",
	"internal/ids":         "ids",
	"internal/ipcerr":      "error codes of the wire",
	"internal/jsonx":       "JSON helpers",
	"internal/kirapaths":   "paths under the home",
	"internal/kiraschema":  "table names",
	"internal/kiratime":    "time format",
	"internal/linewriter":  "line splitting",
	"internal/llmprompts":  "prompt texts",
	"internal/localsock":   "local socket",
	"internal/loginshell":  "user's shell environment",
	"internal/mcpcall":     "MCP call shapes",
	"internal/mcphttp":     "MCP server over HTTP",
	"internal/notify":      "change subscriptions",
	"internal/palette":     "colour names",
	"internal/procgroup":   "child process groups",
	"internal/ptyfile":     "pty file handling",
	"internal/redact":      "redaction of text, JSON and argv",
	"internal/secrets":     "encryption at rest",
	"internal/sqlb":        "SQL builder",
	"internal/sqlitex":     "SQLite",
	"internal/tokenauth":   "bearer tokens",
	"internal/toolexec":    "runs a tool",

	"packages/theme/src/i18n": "message catalog",

	"internal/boundmethods":     "the program: method table",
	"internal/lenframe":         "the program: framing",
	"internal/logging":          "the program: logs",
	"internal/sidecar":          "the program: transport",
	"internal/sidecar/hostcall": "the program: calls to the shell",
	"internal/wireschema":       "the program: schema hash",
}

// BlockTables are the tables of the block's data; every other table is the core's.
var BlockTables = []string{
	"ade_db_audit", "api_collections", "api_grpc_history", "api_items", "api_response_history", "api_variable_history",
	"api_variables", "connection_filter_history", "connection_mask_reviewed", "connection_mask_rules",
	"connection_metadata_cache", "connection_saved_queries", "connections", "environment_variable_history",
	"environment_variables", "environments",
}

// SplitTables hold rows of both sides.
var SplitTables = []string{"config_last_valid", "runner_grants", "secret_values"}
