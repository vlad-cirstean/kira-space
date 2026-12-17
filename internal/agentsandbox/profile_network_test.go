package agentsandbox

import (
	"slices"
	"strings"
	"testing"
)

// Network off admits loopback only on the run's ports and no blanket unix-socket connect.
func TestProfileNetworkOffNarrow(t *testing.T) {
	p := basePolicy()
	p.Network, p.Ports = NetworkOff, []int{4100, 4200}
	out := Profile(p, fakeRuntime())
	for _, bad := range []string{`(remote unix-socket))`, `"localhost:*") (remote ip`} {
		if strings.Contains(out, bad) {
			t.Fatalf("profile keeps a blanket allow %q:\n%s", bad, out)
		}
	}
	for _, want := range []string{`(allow network-outbound (remote ip "localhost:4100"))`, `(allow network-outbound (remote ip "localhost:4200"))`} {
		if !strings.Contains(out, want) {
			t.Fatalf("profile lacks %q", want)
		}
	}
	if strings.Contains(out, `localhost:*"))`+"\n"+`(allow network-outbound`) {
		t.Fatal("loopback outbound is not limited to the ports")
	}
	if !strings.Contains(out, "docker") {
		t.Fatal("profile does not close Docker's socket")
	}
}

// A toolchain PATH entry in a shared home dir grants the bin dir, never credentials beside it.
func TestPathPrefixesSharedHomeDirs(t *testing.T) {
	home := "/Users/ada"
	path := strings.Join([]string{home + "/.cargo/bin", home + "/.local/bin", home + "/.docker/bin", home + "/.nvm/versions/node/v22/bin"}, ":")
	got := PathPrefixes(path, home)
	want := []string{home + "/.cargo", home + "/.local/bin", home + "/.docker/bin", home + "/.nvm/versions/node/v22"}
	if !slices.Equal(got, want) {
		t.Fatalf("PathPrefixes = %v, want %v", got, want)
	}
}

// A hardened run never reads credential files the cargo, docker and git helpers keep; a plain one
// has no such deny.
func TestProfileCredentialReadsDenied(t *testing.T) {
	rt := fakeRuntime()
	rt.PathPrefixes = []string{"/Users/ada/.cargo"}
	plain := Profile(basePolicy(), rt)
	hard := basePolicy()
	hard.Harden = true
	out := Profile(hard, rt)
	if strings.Contains(plain, ".docker/config.json") || strings.Count(plain, "Keychains") >= strings.Count(out, "Keychains") {
		t.Fatal("an unhardened profile carries the hardening denies")
	}
	if strings.Contains(out, `(subpath "/Users/ada/.config/git")`) {
		t.Fatal("whole ~/.config/git is readable")
	}
	allow := strings.Index(out, "(allow file-read-data")
	for _, f := range []string{"/Users/ada/.cargo/credentials.toml", "/Users/ada/.docker/config.json", "/Users/ada/.config/git/credentials"} {
		deny := strings.Index(out, `(literal "`+f+`")`)
		if deny < allow || !strings.Contains(out[strings.LastIndex(out[:deny], "\n(")+1:deny], "deny file-read-data") {
			t.Fatalf("%s is not denied after the read allow", f)
		}
	}
}
