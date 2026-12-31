package main

import (
	"path"
	"strings"
)

const (
	modulePath = "github.com/kirathecat/kira-studio/"
	appPrefix  = "apps/kira-space/internal/"

	areaTesting = "testing"
	areaUtil    = "util"
	areaWiring  = "wiring"
	areaStorage = "storage"
)

// blockAreas stay in Go.
var blockAreas = []string{"studio", "api", "agentapi", "mcpexec"}

// areaTable is the one assignment of packages to areas. A package takes the longest matching
// prefix. "@" stands for apps/kira-space/internal/. A package that matches nothing is an error.
var areaTable = map[string]string{
	"studio":   "@adapterhost @adapters @connections @connfiles @datagrip @enginecache @mask @maskreview @maskrules @page @queryplan @tableref @tree @preconnect",
	"api":      "@httpclient @grpcclient @apifiles @postman @environments",
	"agentapi": "@agentapi @apiaccess @keptvars",
	"mcpexec":  "@dbmcp @execcmd @execrules @dbaudit @prepared @clisetup",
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
	areaStorage:  "@storage @oplog internal/kiraschema internal/sqlitex internal/sqlb internal/appstorage internal/appsettings",
	"files": "internal/fileservice internal/fswatch internal/configfs internal/filelock internal/embedded " +
		"@filesearch @codeworkspace @openedfiles @filehandlers @filetypes @editorlaunch",
	"process": "internal/procgroup internal/procroots internal/toolexec internal/loginshell internal/linewriter @cliprobe",
	"os": "internal/shell internal/windowsvc internal/keepawake internal/metrics internal/imageclip @imageclip internal/startupfail " +
		"internal/secrets internal/appupdate internal/releaseline internal/logging internal/desknotify @localauth internal/localsock",
	"approve": "internal/approvals internal/prompts internal/notify",
	areaWiring: "@bridge @appwire @appboot @appcore @buildinfo @config internal/sidecar internal/wireschema internal/boundmethods " +
		"internal/appevent internal/kirapaths apps/kira-space/cmd/kira-backend apps/kira-space/cmd/genwire apps/kira-space/frontend",
	areaTesting: "@flowharness @flows @ipcfixture internal/flowtest internal/testx internal/conventiontest internal/layeringtest " +
		"apps/kira-space/cmd/wirerecord apps/kira-space/tools @adapters/testsupport internal/runner/runnertest " +
		"internal/agentsandbox/sandboxtest internal/scripts/scriptstest @repocfg/repocfgtest @apifiles/apifilestest scripts " +
		"internal/llmprompts/cmd internal/sidecar/client internal/wirereport",
	areaUtil: "internal/ids internal/ipcerr internal/jsonx internal/kiratime internal/bytelru internal/lenframe internal/credshape " +
		"internal/palette internal/textloss internal/tokenauth packages/theme/src/i18n",
}

// exactAreas hold packages a prefix must not reach: the app's internal root holds only a layering
// test.
var exactAreas = map[string]string{"apps/kira-space/internal": areaTesting}

// Three folders hold one file per area, so their files are assigned one by one.
var bridgeFiles = map[string]string{
	"ade": "adetask adetask_files adetask_review_sync adetask_review_working adetask_validate agentnotify agentsessions reviewagent " +
		"llmprompts repoconfig sessionrestore work windowlaunch capture",
	"harness":  "agent agentcontext agentport agentsettings agentusage",
	"api":      "apiconfig apidata collections environments grpc grpchistory http responsehistory variables",
	"studio":   "connectionconfig connections console datagrip filters maskreview maskrules queries schema tree editwrite studio_events studio_stream app",
	"mcpexec":  "clitools dbmcp dbmcp_api dbmcp_exec dbmcp_scripts dbmcp_tables prepared",
	"agentapi": "keptvars",
	"approve":  "approvals prompts",
	"git":      "gitcredential gitgraph gitservice gitservice_graph gitservice_review gitservice_writes gitwindows",
	"githost":  "githost",
	"files":    "codeworkspace openedfiles filehandlers files",
	"scripts":  "customscripts scriptruns",
	"docker":   "docker",
	"terminal": "terminal",
	"phone":    "mobile mobilenet mobilewrite",
	"proof":    "proof proofclip proofshots",
	"runner":   "hosts",
	"os":       "keepawake lifecycle update windows link browser",

	"configsync": "configsync",
	areaStorage:  "settings layout tabs ops",
}

var repoFiles = map[string]string{
	"ade": "ade_sqlb adeartifact adefacts adehandover adelogs aderepoconfig adereview adesessions adesessionsandbox adetask " +
		"adetaskevent taskfiles trackeditems instant detailscache",
	"api":     "collections environments grpc_history history response_history variablerows variables",
	"studio":  "connections filter_history maskkeys maskreview maskrules metadata_cache saved_queries",
	"mcpexec": "dbaudit",
	"githost": "githostchangerequests",
	"docker":  "docker_restore",
	"files":   "coderepos filehandlerprevious",
	"runner":  "hostgitops runnergrants runnersessions",
	"phone":   "mobiledevices mobiletrustednetwork",
	"proof":   "proof proofcache proofshotlocation",
}

var modelFiles = map[string]string{
	"ade":     "adeartifact adehandover adesession adetask adetaskevent taskfile trackeditem",
	"studio":  "connection console cursor definition maskrule mutations objectstore queries resolvedconnection schema tree treefilter uriescape",
	"api":     "collections grpc responsehistory variables",
	"mcpexec": "dbaudit",
	"githost": "githostchangerequest",
	"git":     "gitreposettings",
	"phone":   "mobiledevice mobilenetwork",
	"files":   "coderepos",
	"scripts": "scriptref",
}

type areaMap struct {
	prefixes                 map[string]string
	bridge, repos, modelData map[string]string
}

func newAreaMap() *areaMap {
	m := &areaMap{prefixes: map[string]string{}, bridge: byName(bridgeFiles), repos: byName(repoFiles), modelData: byName(modelFiles)}
	for area, list := range areaTable {
		for _, p := range strings.Fields(list) {
			m.prefixes[strings.Replace(p, "@", appPrefix, 1)] = area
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

// pkg returns the area of a package path relative to the module, or "" when none matches.
func (m *areaMap) pkg(rel string) string {
	rel = strings.TrimPrefix(rel, modulePath)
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

// file returns the area of a .go file given by its path relative to the module root.
func (m *areaMap) file(rel string) string {
	dir, name := path.Split(rel)
	dir, name = strings.TrimSuffix(dir, "/"), strings.TrimSuffix(name, ".go")
	switch dir {
	case appPrefix + "bridge":
		return orElse(m.bridge[name], areaWiring)
	case appPrefix + "storage/repos":
		return orElse(m.repos[name], areaStorage)
	case appPrefix + "storage/model":
		return orElse(m.modelData[name], areaStorage)
	}
	return m.pkg(dir)
}

func orElse(a, b string) string {
	if a != "" {
		return a
	}
	return b
}
