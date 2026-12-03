package gitops_test

import (
	"regexp"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitops"
)

func TestPullConfigArgs_EscapesBranchName(t *testing.T) {
	t.Parallel()
	for _, tt := range []struct {
		name, branch string
	}{
		// "|" has the lowest ERE precedence: unescaped, "branch.feat+x.rebase" becomes "branch.feat, OR x.rebase" and silently matches unrelated keys.
		{"contains a metacharacter with low ERE precedence", "feat+x"},
		// An unbalanced "(" makes `git config --get-regexp` exit 6 ("invalid key pattern") unescaped, failing the whole PullPreflight.
		{"contains an unbalanced paren", "a(b"},
	} {
		t.Run(tt.name, func(t *testing.T) {
			t.Parallel()
			argv := gitops.PullConfigArgs(tt.branch)
			if len(argv) != 4 || argv[0] != "config" || argv[1] != "--null" || argv[2] != "--get-regexp" {
				t.Fatalf("PullConfigArgs(%q) = %v, want config --null --get-regexp <pattern>", tt.branch, argv)
			}
			pattern := argv[3]
			re, err := regexp.Compile(pattern)
			if err != nil {
				t.Fatalf("PullConfigArgs(%q) produced an uncompilable pattern %q: %v", tt.branch, pattern, err)
			}
			// The escaped branch name matches only itself, never another branch's rebase key or anything outside branch.<name>.rebase.
			if !re.MatchString("branch." + tt.branch + ".rebase") {
				t.Fatalf("pattern %q must match branch.%s.rebase", pattern, tt.branch)
			}
			if re.MatchString("branch.unrelated.rebase") {
				t.Fatalf("pattern %q must not match an unrelated branch's own rebase key", pattern)
			}
			if re.MatchString("pull.somethingelse") {
				t.Fatalf("pattern %q must not match an unrelated pull.* key", pattern)
			}
		})
	}
}

// TestPullConfigArgs_OrdinaryBranchStillMatches guards the fix being additive: an ordinary branch name still matches the same three keys.
func TestPullConfigArgs_OrdinaryBranchStillMatches(t *testing.T) {
	t.Parallel()
	argv := gitops.PullConfigArgs("main")
	re := regexp.MustCompile(argv[3])
	for _, key := range []string{"pull.rebase", "pull.ff", "branch.main.rebase"} {
		if !re.MatchString(key) {
			t.Fatalf("pattern %q must match %q", argv[3], key)
		}
	}
	if re.MatchString("branch.other.rebase") {
		t.Fatalf("pattern %q must not match a different branch's own rebase key", argv[3])
	}
}
