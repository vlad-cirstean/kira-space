package adeflow

import (
	_ "embed"
	"fmt"
	"strconv"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/internal/configfs"
	"github.com/kirathecat/kira-studio/packages/theme/src/i18n"
)

//go:embed agents_intro.md
var agentsIntro string

const folderIntro = "This folder holds playbooks (`<id>.md`) and workflows of the old engine (`<id>.yaml`)."

//go:embed steps_intro.md
var stepsIntro string

// rule documents one cross-field validator check; rules_test.go proves each rejects its example.
type rule struct{ ID, Doc string }

var rules = []rule{
	{"stem", "The file name without `.yaml` equals `id`."},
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

// stepRules are the library folder's cross-field checks.
var stepRules = []string{
	"The file name without `.yaml` equals `id`.",
	"A library step takes the keys of its kind (see each option), never `skip`, `review.implementer` or a result `next` that names a step id.",
	"A result `next` is `next`, `end` or `stop`. `stop` is only for a result with `ok: false`.",
	"The other checks of a workflow step apply (agent body, outside repo, sandbox, results, status ids).",
}

var refOptions = []configfs.DocOption{
	{Path: "steps[].step", Type: "text", Description: "Id of a library step (file name in the steps folder without `.yaml`). The item then takes the library step's values, and only the keys it sets differ."},
	{Path: "steps[].routes", Type: "mapping", Description: "Reference only. Maps a result id of the library step to `next`, `end`, `stop` or a step id of this workflow. Not with `results`."},
	{Path: "steps[].prompt_extra", Type: "text", Description: "Reference only. Text appended to the library step's prompt (agent step) or first message (manual step with a session)."},
}

// DocModel is the workflows folder AGENTS.md source: a playbooks section, then the workflow
// section built by workflowDocModel.
func DocModel() configfs.DocModel {
	return configfs.DocModel{
		App:      "Space",
		Title:    "Workflows",
		Intro:    folderIntro,
		Sections: []configfs.DocModel{PlaybookDocModel(), workflowDocModel()},
	}
}

// workflowDocModel is the YAML workflow section, from the option table, agent catalog and rules.
func workflowDocModel() configfs.DocModel {
	m := configfs.DocModel{
		App:     "Space",
		Title:   "Workflows",
		Intro:   agentsIntro,
		Pattern: "<id>.yaml",
		Format:  "YAML",
	}
	for _, r := range rules {
		m.Rules = append(m.Rules, r.Doc)
	}
	for _, o := range options {
		m.Options = append(m.Options, configfs.DocOption{
			Path:        o.Path,
			Type:        o.Type,
			Required:    o.Required,
			Default:     o.Default,
			Enum:        o.Enum,
			Range:       o.Range,
			Description: optionDoc(o),
		})
		if o.Path == "steps[].settings" {
			m.Options = append(m.Options, settingOptions()...)
		}
		if o.Path == "steps[].id" {
			m.Options = append(m.Options, refOptions[0])
		}
	}
	m.Options = append(m.Options, refOptions[1:]...)
	return m
}

// StepDocModel is the step library AGENTS.md source: workflow step options without workflow-only
// keys.
func StepDocModel() configfs.DocModel {
	m := configfs.DocModel{
		App:     "Space",
		Title:   "Steps",
		Intro:   stepsIntro,
		Pattern: "<id>.yaml",
		Format:  "YAML",
		Rules:   stepRules,
	}
	for _, o := range workflowDocModel().Options {
		rest, ok := strings.CutPrefix(o.Path, "steps[].")
		if !ok || rest == "step" || rest == "skip" || rest == "routes" || rest == "prompt_extra" || rest == "review.implementer" {
			continue
		}
		o.Path = rest
		switch rest {
		case "id":
			o.Description = "Step id. Must equal the file name without `.yaml`; workflows reference the step by it."
		case "results[].next":
			o.Range = "`next`, `end` or `stop`"
			o.Description = "Where the workflow goes after this outcome. A workflow can re-point it with `routes`."
		}
		m.Options = append(m.Options, o)
	}
	return m
}

// optionDoc puts facts derived from kind and flag fields before its line.
func optionDoc(o option) string {
	var parts []string
	if o.Kinds != nil {
		k := kindList(o.Kinds)
		parts = append(parts, strings.ToUpper(k[:1])+k[1:]+" only.")
	}
	if len(o.RequiredOn) > 0 {
		parts = append(parts, "Required on "+kindList(o.RequiredOn)+".")
	}
	return strings.Join(append(parts, o.Doc), " ")
}

func kindList(ks []adewire.StepKind) string {
	return strings.Replace(oneOf(ks), " or ", " and ", 1) + " steps"
}

// settingOptions lists per-agent settings from the stage catalog.
func settingOptions() []configfs.DocOption {
	var out []configfs.DocOption
	for _, set := range stageCatalog {
		out = append(out, configfs.DocOption{
			Path: "steps[].settings." + set.ID,
			Type: "mapping",
		})
		for _, s := range set.Settings {
			args := map[string]string{"min": strconv.Itoa(s.Min), "max": strconv.Itoa(s.Max)}
			out = append(out, configfs.DocOption{
				Path:        fmt.Sprintf("steps[].settings.%s.%s", set.ID, s.Key),
				Type:        "whole number",
				Range:       fmt.Sprintf("minimum %d, maximum %d", s.Min, s.Max),
				Description: i18n.T(s.LabelKey, nil) + ". " + i18n.T(s.HintKey, args),
			})
		}
	}
	return out
}
