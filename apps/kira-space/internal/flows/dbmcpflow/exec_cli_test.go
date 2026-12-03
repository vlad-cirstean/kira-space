package dbmcpflow

import (
	"crypto/sha256"
	"encoding/hex"
	"encoding/json"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execrules"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/approvals"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/modelcontextprotocol/go-sdk/mcp"
)

const execCLIScenario = "dbmcp-exec-cli"

// cliFixture runs exec on docker and gh: fakes for both CLIs, two docker contexts, the exec switch on.
type cliFixture struct {
	*fixture
	sess *mcp.ClientSession
}

// writeDockerContext adds a context to the isolated HOME's docker config, as `docker context create` would.
func writeDockerContext(t *testing.T, home, name, host string) {
	t.Helper()
	sum := sha256.Sum256([]byte(name))
	dir := filepath.Join(home, ".docker", "contexts", "meta", hex.EncodeToString(sum[:]))
	if err := os.MkdirAll(dir, 0o755); err != nil {
		t.Fatal(err)
	}
	meta, _ := json.Marshal(map[string]any{"Name": name, "Metadata": map[string]string{}, "Endpoints": map[string]any{"docker": map[string]string{"Host": host}}})
	if err := os.WriteFile(filepath.Join(dir, "meta.json"), meta, 0o644); err != nil {
		t.Fatal(err)
	}
}

func newCLIFixture(t *testing.T) *cliFixture {
	t.Helper()
	f := newFixture(t, flowharness.WithFakeDocker())
	f.app.Scenario(fakeagent.Scenario{
		Docker: []fakeagent.KubectlRule{
			{Match: "--version", Stdout: "Docker version 27.1.1, build abc123\n"},
			{Match: "ps", Stdout: "CONTAINER ID   IMAGE\nabc123         alpine\n"},
			{Match: "run", Stdout: "hello from alpine\n"},
			{Match: "rm", Stdout: "web\n"},
			{Match: "prune", Stdout: "Total reclaimed space: 0B\n"},
		},
		Gh: []fakeagent.GhRule{
			{Match: "--version", Stdout: "gh version 2.60.0 (2024-11-01)\n"},
			{Match: "pr list", Stdout: `[{"number":12,"title":"Fix it"}]`},
			{Match: "pr comment", Stdout: "https://github.com/acme/api/pull/12#c1\n"},
			{Match: "pr merge", Stdout: "merged\n"},
			{Match: "api", Stdout: "{}\n"},
		},
	})
	writeDockerContext(t, f.app.Home, "colima", "unix:///tmp/colima.sock")
	writeDockerContext(t, f.app.Home, "prod", "tcp://10.0.0.5:2376")
	if err := os.MkdirAll(filepath.Join(f.app.Work, "data"), 0o755); err != nil {
		t.Fatal(err)
	}
	on := true
	if _, err := f.app.W.Settings.Set(bridge.SettingsSetArgs{Patch: model.SettingsPatch{DbMcp: &model.DbMcpPatch{ExecTool: &on}}}); err != nil {
		t.Fatal(err)
	}
	sess, _ := f.studioSession(t, "exec-cli")
	return &cliFixture{fixture: f, sess: sess}
}

func (c *cliFixture) cliArgs(t *testing.T, tool string, n int) string {
	t.Helper()
	b, err := os.ReadFile(filepath.Join(c.app.FakeDir, tool+"-"+string(rune('0'+n))+".args"))
	if err != nil {
		t.Fatalf("%s call %d not recorded: %v", tool, n, err)
	}
	return string(b)
}

// ran counts the recorded runs of tool, version probes included.
func (c *cliFixture) ran(tool string) int {
	b, _ := os.ReadFile(filepath.Join(c.app.FakeDir, tool+".count"))
	n := 0
	for _, ch := range string(b) {
		n = n*10 + int(ch-'0')
	}
	return n
}

func (c *cliFixture) contract(t *testing.T, key string, got any, extra ...flowharness.ContractOption) {
	t.Helper()
	opts := append([]flowharness.ContractOption{flowharness.Mask("id", "requestId", "connectionId", "expiresAtMs", "createdAt", "expiresAt", "startedAt", "durationMs")}, extra...)
	c.app.Contract(t, execCLIScenario, key, got, opts...)
}

func (c *cliFixture) setRules(t *testing.T, key string, rules ...execrules.Rule) {
	t.Helper()
	args := bridge.SettingsSetArgs{Patch: model.SettingsPatch{DbMcp: &model.DbMcpPatch{ExecRules: &rules}}}
	if _, err := c.app.W.Settings.Set(args); err != nil {
		t.Fatal(err)
	}
	if key != "" {
		c.contract(t, "args:SettingsService.Set#"+key, args)
	}
	t.Cleanup(func() {
		empty := []execrules.Rule{}
		_, _ = c.app.W.Settings.Set(bridge.SettingsSetArgs{Patch: model.SettingsPatch{DbMcp: &model.DbMcpPatch{ExecRules: &empty}}})
	})
}

func execRule(action, tool string, verbs, targets, effects []string) execrules.Rule {
	return execrules.Rule{Action: execcmd.Action(action), Tool: tool, Verbs: verbs, Targets: targets, Effects: effects}
}

// refused runs a call that must end in an error containing want and raise no approval.
func (c *cliFixture) refused(t *testing.T, cmd, effect string, outside bool, want string) string {
	t.Helper()
	res := callTool(t, c.sess, "exec", execCall(cmd, effect, outside))
	if !res.IsError || !strings.Contains(text(res), want) {
		t.Fatalf("%s = error %v %q, want an error containing %q", cmd, res.IsError, text(res), want)
	}
	if c.queueLen(t) != 0 {
		t.Fatalf("%s parked an approval", cmd)
	}
	return text(res)
}

func TestExecCLI(t *testing.T) {
	c := newCLIFixture(t)
	anyOf := []string{"*"}

	t.Run("dockerRead", func(t *testing.T) {
		res := callTool(t, c.sess, "exec", execCall("docker --context colima ps -a", "read", false))
		if res.IsError || !strings.Contains(text(res), "abc123") {
			t.Fatalf("read = error %v %q", res.IsError, text(res))
		}
		if got := c.cliArgs(t, "docker", c.ran("docker")); got != "--context\ncolima\nps\n-a" {
			t.Fatalf("docker argv = %q", got)
		}
		if c.queueLen(t) != 0 {
			t.Fatal("a read on the default allow parked an approval")
		}
		c.contract(t, "dockerRead", decodeResult[map[string]any](t, res))
	})

	t.Run("dockerUnknownContext", func(t *testing.T) {
		c.contract(t, "dockerUnknownContext", map[string]string{"error": c.refused(t, "docker --context nope ps", "read", false, `no docker context "nope"; contexts: colima, default, prod`)})
	})

	t.Run("dockerNoContext", func(t *testing.T) {
		got := c.refused(t, "docker ps", "read", false, "--context is required")
		if !strings.Contains(got, "Form: docker --context CTX") {
			t.Fatalf("refusal lacks the grammar: %s", got)
		}
	})

	t.Run("dockerRunMount", func(t *testing.T) {
		ch := callToolAsync(c.sess, "exec", execCall("docker --context colima run --rm -v ./data:/data:ro -v cache:/cache -p 8080:80 -e LOG=debug alpine ls /data", "write", false))
		p := c.pending(t)
		pl := string(p.Item.Payload)
		if p.Item.Kind != approvals.KindExecRun || p.Class != "write" || p.Item.Target.Name != "colima" || p.Item.Target.Kind != "docker" ||
			p.Item.Target.Location != "unix:///tmp/colima.sock" {
			t.Fatalf("item = %+v payload %s", p.Item, pl)
		}
		st := firstStage(t, p.Item.Payload)
		if st.View == nil {
			t.Fatalf("no view: %s", pl)
		}
		mounts := field(t, st.View, "mounts")
		if got := fieldOrder(st.View); got != "action image command ports env mounts autoRemove" {
			t.Fatalf("card order = %q", got)
		}
		if mounts.Values[0].Note != "" || !strings.Contains(mounts.Values[1].Note, "host files") || strings.Contains(mounts.Values[1].Note, "read-write") ||
			!strings.Contains(fieldNote(field(t, st.View, "autoRemove")), "filesystem is lost") {
			t.Fatalf("mounts %+v, want no note on the read-only mount, a host files note on the other, an --rm note", mounts)
		}
		if got := partKinds(mounts.Values[0]); got != "path sep path sep value" {
			t.Fatalf("mount parts = %v", got)
		}
		if len(mounts.Values) != 2 || valueTone(mounts, 0) != execcmd.ToneOK || valueTone(mounts, 1) != execcmd.ToneWarn {
			t.Fatalf("mount tones = %+v, want ok (read-only) then warn (read-write)", mounts.Values)
		}
		ports := field(t, st.View, "ports")
		if ports.Shape != execcmd.ShapePort || partKinds(ports.Values[0]) != "number sep number" {
			t.Fatalf("ports = %+v, want a port shape of host and container numbers", ports)
		}
		if got := fieldGroup(mounts) + " " + fieldGroup(field(t, st.View, "env")) + " " + fieldGroup(field(t, st.View, "image")); got != "storage/mount environment/kv subject/" {
			t.Fatalf("groups = %q", got)
		}
		if valueTone(field(t, st.View, "autoRemove"), 0) != execcmd.ToneWarn {
			t.Fatalf("--rm tone = %q, want warn", valueTone(field(t, st.View, "autoRemove"), 0))
		}
		if fieldText(field(t, st.View, "image")) != "alpine" || fieldText(field(t, st.View, "command")) != "ls /data" {
			t.Fatalf("fields = %+v, want the image and the inner command", st.View.Fields)
		}
		c.contract(t, "dockerRunMount", p.Item, flowharness.Replace(c.app.Work, "<work>"))
		before := c.ran("docker")
		c.answerItems(t, true, p.Item.ID)
		res := wait(t, ch)
		if res.IsError || !strings.Contains(text(res), "hello from alpine") || c.ran("docker") != before+1 {
			t.Fatalf("approved run = error %v %q", res.IsError, text(res))
		}
	})

	t.Run("dockerRunAlwaysAsks", func(t *testing.T) {
		c.setRules(t, "", execRule("allow", "docker", anyOf, anyOf, anyOf))
		ch := callToolAsync(c.sess, "exec", execCall("docker --context colima run --rm alpine true", "write", false))
		p := c.pending(t)
		c.answerItems(t, false, p.Item.ID)
		if res := wait(t, ch); !res.IsError {
			t.Fatalf("denied run executed: %s", text(res))
		}
	})

	t.Run("dockerRunMountOutside", func(t *testing.T) {
		cmd := "docker --context colima run -v /var/run/docker.sock:/s alpine true"
		c.refused(t, cmd, "write", false, "outside the worktree")
		before := c.ran("docker")
		ch := callToolAsync(c.sess, "exec", execCall(cmd, "write", true))
		p := c.pending(t)
		if !strings.Contains(string(p.Item.Payload), `"outside":true`) {
			t.Fatalf("payload = %s, want a raw outside card", p.Item.Payload)
		}
		c.answerItems(t, false, p.Item.ID)
		if res := wait(t, ch); !res.IsError || c.ran("docker") != before {
			t.Fatalf("denied outside run = error %v, spawned %d", res.IsError, c.ran("docker")-before)
		}
	})

	// An approval never overrides a deny rule or the context check: the raw path judges the same target.
	t.Run("outsideHonorsDenyRules", func(t *testing.T) {
		const mount = " run -v /var/run/docker.sock:/s alpine true"
		c.setRules(t, "", execRule("deny", "docker", anyOf, []string{"prod"}, anyOf))
		before := c.ran("docker")
		c.refused(t, "docker --context prod"+mount, "write", true, `denied by the exec rule "deny docker any verb on prod"`)
		c.refused(t, "docker --context=prod"+mount, "write", true, "denied by the exec rule")
		c.refused(t, "docker"+mount, "write", true, "the target of this raw command cannot be read")
		c.refused(t, "docker --context nope"+mount, "write", true, `no docker context "nope"`)
		// -H names another daemon, so the context says nothing; after the verb -c is --cpu-shares, not a context.
		c.refused(t, "docker --context colima -H tcp://prod:2375"+mount, "write", true, "the target of this raw command cannot be read")
		ch0 := callToolAsync(c.sess, "exec", execCall("docker --context colima run -c 512 alpine true", "write", true))
		p0 := c.pending(t)
		c.answerItems(t, false, p0.Item.ID)
		if res := wait(t, ch0); !res.IsError || strings.Contains(text(res), "no docker context") {
			t.Fatalf("docker run -c 512 = %q, want the card, not a context refusal", text(res))
		}
		if c.ran("docker") != before {
			t.Fatalf("a refused raw command spawned docker %d times", c.ran("docker")-before)
		}
		// Another target is not denied: the raw card is raised as before.
		ch := callToolAsync(c.sess, "exec", execCall("docker --context colima"+mount, "write", true))
		p := c.pending(t)
		c.answerItems(t, false, p.Item.ID)
		if res := wait(t, ch); !res.IsError {
			t.Fatalf("denied outside run = %s", text(res))
		}
	})

	// An outside note carries the flag as written: -f for --force, so the card puts it on the -f line. (git has the
	// only outside note with a short letter of its own, but a git session runs no outside command.)
	t.Run("outsideShortFlag", func(t *testing.T) {
		before := c.ran("docker")
		ch := callToolAsync(c.sess, "exec", execCall("docker --context colima rm -f --privileged web", "destructive", true))
		p := c.pending(t)
		var flags []string
		for _, n := range cardNotes(t, p.Item.Payload) {
			flags = append(flags, n.Flag)
		}
		if strings.Join(flags, ",") != "--force,--privileged" {
			t.Fatalf("notes = %v, want --force and --privileged", flags)
		}
		assertNoteArgs(t, p.Item.Payload, "-f", "--privileged")
		c.contract(t, "outsideShortFlag", p.Item)
		c.answerItems(t, false, p.Item.ID)
		if res := wait(t, ch); !res.IsError || c.ran("docker") != before {
			t.Fatalf("denied outside run = error %v, spawned %d", res.IsError, c.ran("docker")-before)
		}
	})

	t.Run("dockerPrivileged", func(t *testing.T) {
		c.refused(t, "docker --context colima run --privileged alpine true", "write", false, "unknown flag --privileged")
	})

	t.Run("dockerRmForce", func(t *testing.T) {
		ch := callToolAsync(c.sess, "exec", execCall("docker --context prod rm -f web", "destructive", false))
		p := c.pending(t)
		if p.Class != "destructive" || p.Item.Target.Location != "tcp://10.0.0.5:2376" {
			t.Fatalf("item = %+v payload %s", p.Item, p.Item.Payload)
		}
		st := firstStage(t, p.Item.Payload)
		if st.View == nil || fieldOrder(st.View) != "action container force" || !strings.Contains(fieldNote(field(t, st.View, "force")), "without stopping") ||
			strings.Contains(strings.ToLower(fieldNote(field(t, st.View, "force"))), "force") {
			t.Fatalf("-f stage = %+v, want the force note (-f is force on rm, not filter)", st)
		}
		if valueTone(field(t, st.View, "force"), 0) != execcmd.ToneError {
			t.Fatalf("-f tone = %q, want error", valueTone(field(t, st.View, "force"), 0))
		}
		c.contract(t, "dockerRmForce", p.Item)
		before := c.ran("docker")
		c.answerItems(t, false, p.Item.ID)
		if res := wait(t, ch); !res.IsError || c.ran("docker") != before {
			t.Fatalf("denied rm = error %v, spawned %d", res.IsError, c.ran("docker")-before)
		}
	})

	// cardOrder runs a command whose flags are in an order unlike the card's, denies the approval and checks
	// the field ids in card order. Reads need confirm to raise a card.
	cardOrder := func(t *testing.T, key, cmd, effect string, want string) {
		t.Helper()
		call := execCall(cmd, effect, false)
		if effect == "read" {
			call["confirm"] = "show the card"
		}
		ch := callToolAsync(c.sess, "exec", call)
		p := c.pending(t)
		st := firstStage(t, p.Item.Payload)
		if st.View == nil || fieldOrder(st.View) != want {
			t.Fatalf("%s card order = %q, want %q", cmd, fieldOrder(st.View), want)
		}
		c.contract(t, key, p.Item, flowharness.Replace(c.app.Work, "<work>"))
		c.answerItems(t, false, p.Item.ID)
		wait(t, ch)
	}

	t.Run("cardOrderDockerExec", func(t *testing.T) {
		cardOrder(t, "cardOrderDockerExec", "docker --context colima exec -u app -e A=1 -w /srv web ls /", "write",
			"action container command env workdir user")
	})

	t.Run("cardOrderDockerLogs", func(t *testing.T) {
		cardOrder(t, "cardOrderDockerLogs", "docker --context colima logs -t --since 5m --tail 50 web", "read",
			"action container tail since timestamps")
	})

	t.Run("cardOrderGhAPI", func(t *testing.T) {
		cardOrder(t, "cardOrderGhAPI", "gh api repos/acme/api/issues --paginate -f state=open -X GET", "read",
			"action endpoint method fields paginate")
	})

	t.Run("cardOrderGhList", func(t *testing.T) {
		cardOrder(t, "cardOrderGhList", "gh pr list --json number --limit 5 --author @me --state open -R acme/api", "read",
			"action state author limit json")
	})

	t.Run("dockerPruneDenyRule", func(t *testing.T) {
		c.setRules(t, "dockerPruneDenyRule", execRule("deny", "docker", []string{"system"}, anyOf, []string{"destructive"}))
		before := c.ran("docker")
		got := c.refused(t, "docker --context prod system prune -f", "destructive", false, "is denied by the exec rule")
		if !strings.Contains(got, "on Docker context prod") || c.ran("docker") != before {
			t.Fatalf("deny = %q, spawned %d", got, c.ran("docker")-before)
		}
		c.contract(t, "dockerPruneDenyRule", map[string]string{"error": got})
		c.refused(t, "docker --context prod system prune", "destructive", false, "system prune needs -f")
	})

	t.Run("dockerLogin", func(t *testing.T) {
		before := c.ran("docker")
		got := c.refused(t, "docker login", "write", true, "touches docker's credentials")
		if c.ran("docker") != before {
			t.Fatal("docker login was spawned")
		}
		c.contract(t, "dockerLogin", map[string]string{"error": got})
	})

	t.Run("ghRead", func(t *testing.T) {
		res := callTool(t, c.sess, "exec", execCall("gh pr list -R acme/api --json number,title", "read", false))
		if res.IsError || !strings.Contains(text(res), "Fix it") {
			t.Fatalf("read = error %v %q", res.IsError, text(res))
		}
		if got := c.cliArgs(t, "gh", c.ran("gh")); got != "pr\nlist\n-R\nacme/api\n--json\nnumber,title" {
			t.Fatalf("gh argv = %q", got)
		}
		if c.queueLen(t) != 0 {
			t.Fatal("a read on the default allow parked an approval")
		}
		c.contract(t, "ghRead", decodeResult[map[string]any](t, res))
	})

	t.Run("ghNoRepo", func(t *testing.T) {
		got := c.refused(t, "gh pr list", "read", false, "-R is required")
		if !strings.Contains(got, "Form: gh -R") {
			t.Fatalf("refusal lacks the grammar: %s", got)
		}
	})

	t.Run("ghMerge", func(t *testing.T) {
		ch := callToolAsync(c.sess, "exec", execCall("gh pr merge 12 --auto --delete-branch --squash -R acme/api", "destructive", false))
		p := c.pending(t)
		if p.Item.Kind != approvals.KindExecRun || p.Class != "destructive" || p.Item.Target.Name != "acme/api" || p.Item.Target.Kind != "github" || p.Item.Target.Location != "github.com" {
			t.Fatalf("item = %+v", p.Item)
		}
		st := firstStage(t, p.Item.Payload)
		if st.View == nil || fieldText(field(t, st.View, "action")) != "pr merge" || fieldText(field(t, st.View, "pullRequest")) != "12" ||
			hasField(st.View, "repo") || fieldText(field(t, st.View, "mergeMethod")) != "squash" || !strings.Contains(fieldNote(field(t, st.View, "mergeMethod")), "one commit") {
			t.Fatalf("gh merge stage = %+v", st)
		}
		if got := fieldOrder(st.View); got != "action pullRequest mergeMethod deleteBranch autoMerge" {
			t.Fatalf("card order = %q", got)
		}
		if valueTone(field(t, st.View, "deleteBranch"), 0) != execcmd.ToneWarn || valueTone(field(t, st.View, "mergeMethod"), 0) != "" {
			t.Fatalf("tones = delete-branch %q, squash %q, want warn and neutral", valueTone(field(t, st.View, "deleteBranch"), 0), valueTone(field(t, st.View, "mergeMethod"), 0))
		}
		c.contract(t, "ghMerge", p.Item)
		before := c.ran("gh")
		c.answerItems(t, false, p.Item.ID)
		if res := wait(t, ch); !res.IsError || c.ran("gh") != before {
			t.Fatalf("denied merge = error %v, spawned %d", res.IsError, c.ran("gh")-before)
		}
	})

	t.Run("ghAllowRule", func(t *testing.T) {
		c.setRules(t, "ghAllowRule", execRule("allow", "gh", []string{"pr"}, []string{"github.com/acme/*"}, []string{"write"}))
		res := callTool(t, c.sess, "exec", execCall("gh pr comment 12 -b hi -R acme/api", "write", false))
		if res.IsError || !strings.Contains(text(res), "pull/12") || c.queueLen(t) != 0 {
			t.Fatalf("allowed write = error %v %q queue %d", res.IsError, text(res), c.queueLen(t))
		}
		// The rule names acme only: another owner still asks.
		ch := callToolAsync(c.sess, "exec", execCall("gh pr comment 12 -b hi -R other/api", "write", false))
		p := c.pending(t)
		c.answerItems(t, false, p.Item.ID)
		wait(t, ch)
	})

	// The probe reads -R as the table path does: HOST/OWNER/REPO, so a rule on github.com/acme/* denies the raw form too.
	t.Run("ghOutsideHonorsDenyRules", func(t *testing.T) {
		c.setRules(t, "", execRule("deny", "gh", anyOf, []string{"github.com/acme/*"}, anyOf))
		before := c.ran("gh")
		c.refused(t, "gh pr merge 7 -R acme/api --admin", "destructive", true, "denied by the exec rule")
		c.refused(t, "gh pr merge 7 --repo=acme/api --admin", "destructive", true, "denied by the exec rule")
		if c.ran("gh") != before {
			t.Fatal("a denied raw gh command was spawned")
		}
	})

	t.Run("ghApiDelete", func(t *testing.T) {
		ch := callToolAsync(c.sess, "exec", execCall("gh api -X DELETE repos/acme/api/git/refs/heads/x", "destructive", false))
		p := c.pending(t)
		if p.Class != "destructive" || !strings.Contains(string(p.Item.Payload), "gh api -X DELETE repos/acme/api/git/refs/heads/x") {
			t.Fatalf("item = %+v payload %s", p.Item, p.Item.Payload)
		}
		c.contract(t, "ghApiDelete", p.Item)
		c.answerItems(t, false, p.Item.ID)
		wait(t, ch)
		ch = callToolAsync(c.sess, "exec", execCall("gh api -X POST repos/acme/api/issues -f title=x", "write", false))
		p = c.pending(t)
		if p.Class != "write" {
			t.Fatalf("a POST is %s, want write", p.Class)
		}
		c.answerItems(t, false, p.Item.ID)
		wait(t, ch)
		for _, cmd := range []string{"gh api graphql -f query=x", "gh api repos/{owner}/{repo}/pulls", "gh api repos/acme/api/issues --input f", "gh api repos/acme/api/issues -F a=@file", "gh api repos/acme/api/issues -f title=x"} {
			c.refused(t, cmd, "write", false, "")
		}
	})

	t.Run("ghAuth", func(t *testing.T) {
		before := c.ran("gh")
		for _, cmd := range []string{"gh auth token", "gh config get oauth_token"} {
			c.refused(t, cmd, "read", true, "touches gh's credentials")
		}
		if c.ran("gh") != before {
			t.Fatal("a credential command was spawned")
		}
	})

	t.Run("cliList", func(t *testing.T) {
		res, err := c.app.W.DbMcp.ExecTools(ctx, bridge.ExecToolsArgs{})
		if err != nil {
			t.Fatal(err)
		}
		by := map[string]bridge.ExecTool{}
		for _, tool := range res.Tools {
			by[tool.Binary] = tool
		}
		d := by["docker"]
		g := by["gh"]
		if g.Status.Kind != "ok" || g.Status.Version != "2.60.0" || g.Target != "name" {
			t.Fatalf("gh = %+v, want installed 2.60.0", g)
		}
		hasLogin := false
		for _, st := range g.Setup.Steps {
			hasLogin = hasLogin || st.Purpose == "login" && st.Command == "gh auth login"
		}
		if !hasLogin {
			t.Fatalf("gh setup = %+v, want a login step", g.Setup.Steps)
		}
		if d.Status.Kind != "ok" || d.Status.Version != "27.1.1" || d.Target != "name" || len(d.Setup.Steps) == 0 {
			t.Fatalf("docker = %+v, want installed 27.1.1", d)
		}
		c.contract(t, "cliList", res, flowharness.Replace(c.app.BinDir, "<bin>"))
	})
}
