package adeflow

import (
	"github.com/kirathecat/kira-studio/internal/configfs"
)

const folderIntro = "This folder holds playbooks (`<id>.md`)."

// rule documents one cross-field validator check; rules_test.go proves each rejects its example.
type rule struct{ ID, Doc string }

var rules = []rule{
	{"steps", "`steps` is not empty and at least one step is not skipped."},
	{"unique-step", "Step ids are unique."},
	{"kind-keys", "A step takes only the keys of its kind (see each option)."},
	{"agent-body", "An agent step has either `prompt` (with optional `allowed_tools`) or `smart_script` (with optional `params`), never both."},
	{"outside-repo", "`outside_repo: true` takes no `runs_on`, and its `prompt` or `command` uses no `{repo}` or `{branch}`. On a manual step it needs `session: true`."},
	{"manual-session", "A manual step takes `prompt`, `settings`, `agent` and `sandbox` only with `session: true`."},
	{"script-results", "A script step declares no `results`, or exactly `done` (ok: true) then `failed` (ok: false)."},
	{"unique-result", "Result ids are unique in a step. `needs_input` is reserved."},
	{"routes", "`next` is `next`, `end`, `stop` or a step id. `stop` is only for a result with `ok: false`."},
	{"returns", "A `next` to the same or an earlier step is a return, counted against `max_returns`. It never targets a manual or skipped step."},
	{"forward", "At least one result of a step leads forward."},
	{"implementer", "`review.implementer` is an earlier agent step without `smart_script`."},
	{"sandbox-off", "`sandbox` with `access: off` takes no other key."},
	{"sandbox-paths", "Sandbox paths are absolute or start with `~/`. They never name the root, the home folder or an ancestor of it, an agent config folder or the keychain folder."},
	{"runtime-checks", "Whether a `status` exists and whether an `only <repo>` repo exists is checked when a task runs, not when the file loads."},
	{"reference", "A step with `step` references a library step that exists and is valid. It takes no `kind`. `id` defaults to the `step` value."},
	{"overrides", "On a reference, a scalar or list key replaces the library value. `params` and `settings` merge by key. `sandbox` and `results` replace whole."},
	{"ref-routes", "On a reference, `routes` re-points results by id and `results` replaces the list. Both together are an error."},
	{"prompt-extra", "`prompt_extra` is only for a referenced agent step with a prompt or a referenced manual step with `session: true`."},
}

// DocModel is the workflows folder AGENTS.md source: the playbooks section.
func DocModel() configfs.DocModel {
	return configfs.DocModel{
		App:      "Space",
		Title:    "Workflows",
		Intro:    folderIntro,
		Sections: []configfs.DocModel{PlaybookDocModel()},
	}
}
