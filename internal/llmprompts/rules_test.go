package llmprompts

import (
	"strings"
	"testing"
)

// oneRuleSource: each agent-facing rule reads as one phrase in exactly one fragment; every other
// entry includes the fragment instead of restating it.
var oneRuleSource = map[ID][]string{
	"space.rule.gitLocal":       {"run local git in Bash"},
	"space.rule.gitBookkeeping": {"Never git worktree", "worktree.add, branch.switch"},
	"space.rule.gitNetwork":     {"(asks the user), clone", "else state remote.fetch"},
	"space.rule.rebaseBase":     {"Kira never detects", "call state branch.base"},
	"space.rule.finish":         {"handover draft, then", "state step.finish once"},
	"space.rule.folder":         {"README.md there has the format", "check state.yaml fileErrors"},
	"space.rule.links":          {"links.yaml"},
	"space.rule.playbooks":      {"(state workflow.pick)"},
	"space.rule.status":         {"state status.set, free text"},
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
