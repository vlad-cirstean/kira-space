package agentsandbox

import (
	"fmt"
	"path/filepath"
	"regexp"
	"slices"
	"strings"

	"github.com/kirathecat/kira-studio/internal/harness"
)

var shellRC = []string{".zshenv", ".zprofile", ".zshrc", ".zlogin", ".bashrc", ".bash_profile", ".profile"}

// readAllows lists every path the profile re-admits for reading under the broad home deny.
func readAllows(p Policy, rt Runtime) []string {
	var allowRead []string
	if rt.Home != "" {
		h := rt.Home
		allowRead = append(allowRead, agentConfig(rt.Agent)...)
		allowRead = append(allowRead, lit(filepath.Join(h, ".gitconfig")))
		// Literals, not the folder: git's store helper keeps `credentials` beside them.
		for _, f := range []string{"config", "ignore", "attributes"} {
			allowRead = append(allowRead, lit(filepath.Join(h, ".config", "git", f)))
		}
		for _, f := range shellRC {
			allowRead = append(allowRead, lit(filepath.Join(h, f)))
		}
		allowRead = append(allowRead, sub(filepath.Join(h, "Library", "Keychains")))
	}
	allowRead = append(allowRead, subs(rt.PathPrefixes)...)
	if rt.Agent.InstallPrefix != "" {
		allowRead = append(allowRead, sub(rt.Agent.InstallPrefix))
	}
	allowRead = append(allowRead, subs(p.Read)...)
	allowRead = append(allowRead, subs(p.Allow)...)
	allowRead = append(allowRead, subs(p.Write)...)
	for _, g := range p.Git {
		allowRead = append(allowRead, sub(g.GitDir))
		if g.Linked() {
			allowRead = append(allowRead, sub(g.CommonDir))
		}
	}
	allowRead = append(allowRead, sub(p.Scratch), sub(p.Cache))
	if p.ConfigDir != "" {
		allowRead = append(allowRead, rx("^"+regexp.QuoteMeta(p.ConfigDir)+"/"+regexp.QuoteMeta(p.RunID)+`-([0-9]+\.mcp|app\.[a-z]+)\.json$`))
	}
	if p.ContextDir != "" {
		allowRead = append(allowRead, sub(p.ContextDir))
	}
	for _, f := range p.ReadFiles {
		allowRead = append(allowRead, lit(f))
	}
	return allowRead
}

// Profile renders the Seatbelt profile for p; later rules win, so sections run from broad allows to
// specific denies.
func Profile(p Policy, rt Runtime) string {
	b := &sbpl{}
	b.line("(version 1)")
	b.line(fmt.Sprintf(";; %s run=%s access=%s network=%s", GeneratorVersion, p.RunID, p.Access, p.Network))
	if len(p.Ports) > 0 {
		b.line(";; loopback ports: " + joinInts(p.Ports))
	}
	b.line("(allow default)")

	b.section("escapes")
	b.line("(deny appleevent-send)")
	b.rule("deny", "mach-lookup", gname("com.apple.coreservices.launchservicesd"), gprefix("com.apple.lsd."), gname("com.apple.pasteboard.1"))
	b.line("(deny signal)")
	b.line("(allow signal (target same-sandbox))")

	b.section("reads")
	denyRead := []string{sub("/Users"), sub("/Volumes")}
	if rt.Home != "" && !under(rt.Home, "/Users") && !under(rt.Home, "/Volumes") {
		denyRead = append(denyRead, sub(rt.Home))
	}
	b.rule("deny", "file-read-data", denyRead...)
	allowRead := readAllows(p, rt)
	b.rule("allow", "file-read-data", dedupe(allowRead)...)
	if p.Harden && rt.Home != "" {
		// A toolchain tree granted by its bin dir (rustup, Docker Desktop) still holds secrets.
		dirs, files := harness.HardenReadDirs(rt.Home), harness.HardenReadFiles(rt.Home)
		deny := make([]string, 0, len(dirs)+len(files))
		for _, d := range dirs {
			deny = append(deny, sub(d))
		}
		for _, f := range files {
			deny = append(deny, lit(f))
		}
		b.rule("deny", "file-read-data", deny...)
	}

	b.section("writes")
	b.line("(deny file-write*)")
	allowWrite := []string{
		lit("/dev/null"), lit("/dev/zero"), lit("/dev/tty"), lit("/dev/dtracehelper"),
		rx(`^/dev/ttys[0-9]+$`), rx(`^/dev/fd/`), sub(p.Scratch), sub(p.Cache),
	}
	if rt.UserTemp != "" {
		allowWrite = append(allowWrite, sub(rt.UserTemp))
	}
	if rt.UserCache != "" {
		allowWrite = append(allowWrite, sub(rt.UserCache))
	}
	if rt.Home != "" {
		allowWrite = append(allowWrite, agentConfig(rt.Agent)...)
	}
	b.rule("allow", "file-write*", allowWrite...)
	if len(p.Allow) > 0 {
		b.section("allow paths")
		b.rule("allow", "file-write*", subs(p.Allow)...)
	}

	if p.Access == AccessWrite {
		b.section("worktrees")
		b.rule("allow", "file-write*", subs(p.Write)...)
		gitRules(b, p)
	}

	if len(p.DenyWrite) > 0 {
		b.section("read-only files")
		lits := make([]string, len(p.DenyWrite))
		for i, f := range p.DenyWrite {
			lits[i] = lit(f)
		}
		b.rule("deny", "file-write*", lits...)
	}

	protectWrites(b, rt, p.Harden)

	b.section("network")
	if !p.NetworkOn() {
		b.line("(deny network*)")
		// Loopback only on the run's own ports: a blanket localhost or unix-socket allow reaches
		// Docker's socket, the runner's socket and any local service without auth.
		for _, port := range p.Ports {
			b.line(fmt.Sprintf(`(allow network-outbound (remote ip "localhost:%d"))`, port))
		}
		b.line(`(allow network-bind network-inbound (local ip "localhost:*"))`)
	}
	// Docker's engine socket is a root-equivalent API for the user: closed with network on too.
	b.rule("deny", "network-outbound", dockerSockets(rt)...)
	if p.Harden && rt.SSHAuthSock != "" {
		b.line(fmt.Sprintf("(deny network-outbound (remote unix-socket (path-literal %s)))", q(rt.SSHAuthSock)))
	}
	return b.String()
}

func dockerSockets(rt Runtime) []string {
	paths := []string{"/var/run/docker.sock", "/private/var/run/docker.sock"}
	if rt.Home != "" {
		paths = append(paths, filepath.Join(rt.Home, ".docker", "run", "docker.sock"))
	}
	out := make([]string, len(paths))
	for i, p := range paths {
		out[i] = "(remote unix-socket (path-literal " + q(p) + "))"
	}
	return out
}

func agentConfig(n harness.SandboxNeeds) []string {
	out := make([]string, 0, len(n.ConfigDirs)+len(n.ConfigFiles))
	for _, d := range n.ConfigDirs {
		out = append(out, sub(d))
	}
	for _, f := range n.ConfigFiles {
		out = append(out, rx("^"+regexp.QuoteMeta(f)))
	}
	return out
}

func protectWrites(b *sbpl, rt Runtime, harden bool) {
	if rt.Home == "" {
		return
	}
	n := rt.Agent
	protect := make([]string, 0, len(n.ProtectFiles)+len(n.ProtectDirs)+1)
	if len(n.ConfigDirs) > 0 {
		for _, f := range n.ProtectFiles {
			protect = append(protect, lit(filepath.Join(n.ConfigDirs[0], f)))
		}
		for _, d := range n.ProtectDirs {
			protect = append(protect, sub(filepath.Join(n.ConfigDirs[0], d)))
		}
	}
	if harden {
		protect = append(protect, sub(filepath.Join(rt.Home, "Library", "Keychains")))
	}
	b.section("protections")
	b.rule("deny", "file-write*", protect...)
}

// linkedProtected are the files of a linked worktree the exec redirect refuses writes to: the
// pointer and the gitdir's own link files, the set Policy.GitProtect lists.
func (g GitLayout) linkedProtected() []string {
	return append([]string{filepath.Join(g.Worktree, ".git")}, pointerFiles(g.GitDir)...)
}

// WriteProtected reports whether path is the common git dir or a linked worktree's pointer files;
// the exec redirect refuses writes there.
func (g GitLayout) WriteProtected(path string) bool {
	if under(path, g.CommonDir) {
		return true
	}
	return g.Linked() && slices.Contains(g.linkedProtected(), path)
}

// gitRules lets the run write each writable worktree's git common dir except the hook and config
// files, which git runs or reads outside the sandbox, and the pointer files that make git read
// another config. A pointer file is denied rewrite and create but not unlink: `git worktree remove`
// deletes them. The common dir and its worktrees dir also deny unlink, which is Seatbelt's rename
// source, so neither moves aside; a worktree's own admin dir cannot, since removing it is the same
// operation, and Kira checks its pointer on reconcile instead.
func gitRules(b *sbpl, p Policy) {
	if len(p.GitCommon) == 0 {
		return
	}
	b.section("git")
	b.rule("allow", "file-write*", subs(p.GitCommon)...)
	for _, c := range p.GitCommon {
		b.rule("deny", "file-write*", sub(filepath.Join(c, "hooks")), lit(filepath.Join(c, "config")))
	}
	prot := make([]string, len(p.GitProtect))
	for i, f := range p.GitProtect {
		prot[i] = lit(f)
	}
	b.rule("deny", "file-write-data file-write-create", prot...)
	anchors := make([]string, 0, 2*len(p.GitCommon))
	for _, c := range p.GitCommon {
		anchors = append(anchors, lit(c), lit(filepath.Join(c, "worktrees")))
	}
	b.rule("deny", "file-write-unlink", anchors...)
}

func containsPath(list []string, p string) bool {
	for _, l := range list {
		if l == p {
			return true
		}
	}
	return false
}

func under(p, root string) bool { return p == root || strings.HasPrefix(p, root+"/") }

func dedupe(list []string) []string { return appendUnique(nil, list...) }

func joinInts(v []int) string {
	s := make([]string, len(v))
	for i, n := range v {
		s[i] = fmt.Sprint(n)
	}
	return strings.Join(s, ",")
}

type sbpl struct{ strings.Builder }

func (b *sbpl) line(s string) { b.WriteString(s + "\n") }

func (b *sbpl) section(name string) { b.WriteString("\n;; " + name + "\n") }

func (b *sbpl) rule(verb, op string, filters ...string) {
	if len(filters) == 0 {
		return
	}
	b.WriteString("(" + verb + " " + op)
	for _, f := range filters {
		b.WriteString("\n  " + f)
	}
	b.WriteString(")\n")
}

func q(s string) string {
	r := strings.NewReplacer(`\`, `\\`, `"`, `\"`, "\n", `\n`, "\r", `\r`, "\t", `\t`)
	return `"` + r.Replace(s) + `"`
}

func sub(p string) string   { return "(subpath " + q(p) + ")" }
func lit(p string) string   { return "(literal " + q(p) + ")" }
func rx(re string) string   { return `(regex #"` + re + `")` }
func gname(n string) string { return "(global-name " + q(n) + ")" }
func gprefix(n string) string {
	return "(global-name-prefix " + q(n) + ")"
}

func subs(paths []string) []string {
	out := make([]string, len(paths))
	for i, p := range paths {
		out[i] = sub(p)
	}
	return out
}
