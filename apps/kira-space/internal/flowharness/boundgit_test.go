package flowharness

import (
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appwire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wirestream"
)

// Every request the in-process table answers has a bound method under the wire stream's name rule.
func TestGitRequestsHaveBoundMethods(t *testing.T) {
	calls := wirestream.BoundCalls(nil)
	for method := range (boundGit{app: &App{W: &appwire.Wired{}}}).table() {
		if !calls.Has(method) {
			t.Errorf("%s: the typed services have no GitService.%s", method, wirestream.BoundName(method))
		}
	}
}
