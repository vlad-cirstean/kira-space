package llmprompts

import (
	"strings"
	"testing"
)

// oneRuleSource: each agent-facing rule reads as one phrase in exactly one fragment; every other
// entry includes the fragment instead of restating it.
var oneRuleSource = map[ID][]string{
	"space.rule.gitLocal":       {"any git or gh command"},
	"space.rule.gitBookkeeping": {"Kira follows branch switches"},
	"space.rule.gitNetwork":     {"outside any sandbox"},
	"space.rule.worktrees":      {"Task worktree folder:"},
	"space.rule.finish":         {"handover draft, then", "state step.finish once"},
	"space.rule.folder":         {"README.md there has the format", "check state.yaml fileErrors"},
	"space.rule.links":          {"links.yaml"},
	"space.rule.playbooks":      {"(state workflow.pick)"},
	"space.rule.status":         {"Your status: state status.set"},
	"space.rule.stopAgain":      {"Stopping again ends this turn"},
}

func TestOneRuleSource(t *testing.T) {
	for frag, phrases := range oneRuleSource {
		for _, phrase := range phrases {
			if !strings.Contains(mustEntry(frag).Default, phrase) {
				t.Errorf("%s no longer says %q: update the phrase list", frag, phrase)
			}
			for _, e := range registry {
				if e.ID != frag && strings.Contains(e.Default, phrase) {
					t.Errorf("%s restates %q: include %s instead", e.ID, phrase, frag)
				}
			}
		}
	}
}
