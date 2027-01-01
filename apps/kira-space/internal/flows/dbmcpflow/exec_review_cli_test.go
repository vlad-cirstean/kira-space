package dbmcpflow

import (
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/execcmd"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/execrules"
)

// TestExecReviewCLI: a docker result is held by docker's own review setting, not kubectl's, and a
// deny rule added while it waits withholds it.
func TestExecReviewCLI(t *testing.T) {
	c := newCLIFixture(t)
	ps := execCall("docker --context colima ps -a", "read", false)
	all := execcmd.ReviewClasses{Read: true, Write: true, Destructive: true}

	t.Run("kubectlSettingDoesNotHoldDocker", func(t *testing.T) {
		c.setExecReview(t, "kubectl", all)
		res := callTool(t, c.sess, "exec", ps)
		if res.IsError || !strings.Contains(text(res), "alpine") {
			t.Fatalf("docker ps with only kubectl review on = error %v %q, want the output", res.IsError, text(res))
		}
	})

	t.Run("dockerSettingHoldsDocker", func(t *testing.T) {
		c.setExecReview(t, "docker", execcmd.ReviewClasses{Read: true})
		h := c.startExecHeld(t, c.sess, ps)
		p := c.execReviewItem(t, h.req.Item)
		if p.Tool != "docker" || p.Reason != "setting" || !strings.Contains(h.held.Text, "alpine") {
			t.Fatalf("payload = %s, want a docker result held by setting", h.req.Item.Payload)
		}
		if res := c.finish(t, h, true); res.IsError || text(res) != h.held.Text {
			t.Fatalf("result = %s, want exactly the held text", text(res))
		}
	})

	t.Run("denyWhileWaiting", func(t *testing.T) {
		c.setExecReview(t, "docker", execcmd.ReviewClasses{Read: true})
		h := c.startExecHeld(t, c.sess, ps)
		c.patchRules(t, []execrules.Rule{{Action: execcmd.Deny, Tool: "docker", Verbs: []string{"*"}, Targets: []string{"colima"}, Effects: []string{"*"}}})
		res := c.finish(t, h, true)
		if !res.IsError || strings.Contains(text(res), "alpine") || !strings.Contains(text(res), "denied it") {
			t.Fatalf("sent after a deny rule = %q, want it withheld", text(res))
		}
	})
}
