package execcmd

import (
	"fmt"
	"slices"
	"strings"
)

// Plan is a classified Script.
type Plan struct {
	Effect  Effect     `json:"effect"`
	Summary string     `json:"summary"`
	Stages  [][]Result `json:"stages"`
	// Prompt: ask the owner even when a cluster allows reads without asking.
	Prompt bool `json:"prompt,omitempty"`
	// Outside: not classified; the card shows Raw.
	Outside bool   `json:"outside,omitempty"`
	Raw     string `json:"raw,omitempty"`
	// Notes are consequence notes found lexically on an outside command's registered binaries.
	Notes []Note `json:"notes,omitempty"`
}

// Classify renders each command and combines them: the plan's effect is the maximum over stages.
func Classify(s Script, rc RenderCtx) (Plan, error) {
	plan := Plan{Effect: Read}
	var sums []string
	for _, stage := range s.Stages {
		var out []Result
		for _, c := range stage {
			res, err := renderCmd(c, rc)
			if err != nil {
				return Plan{}, err
			}
			out = append(out, res)
			plan.Effect = MaxEffect(plan.Effect, res.Effect)
			plan.Prompt = plan.Prompt || res.Prompt
			sums = append(sums, res.Summary)
		}
		if len(out) > 1 {
			for _, res := range out {
				if res.Effect != Read {
					return Plan{}, &Refusal{Code: "pipe_effect", Msg: "only read commands may be piped; " + res.Summary + " is " + string(res.Effect), Binary: res.Binary, Escapable: true}
				}
			}
		}
		plan.Stages = append(plan.Stages, out)
	}
	for _, stage := range plan.Stages {
		for _, res := range stage {
			if res.Alone && (len(stage) > 1 || len(plan.Stages) > 1) {
				return Plan{}, &Refusal{Code: "alone", Msg: res.Binary + " must be the only command: no pipe, no &&", Binary: res.Binary, Escapable: true}
			}
		}
	}
	plan.Summary = strings.Join(sums, "; ")
	return plan, nil
}

func renderCmd(c Cmd, rc RenderCtx) (Result, error) {
	ent, ok := Lookup(c.Argv[0])
	if !ok {
		return Result{}, &Refusal{Code: "unknown_binary", Msg: fmt.Sprintf("binary %q is not supported", c.Argv[0]), Escapable: true}
	}
	res, err := ent.Render(c.Argv, rc)
	if err != nil {
		return Result{}, err
	}
	for _, rd := range c.Redirects {
		res.Redirs = append(res.Redirs, rd)
		if rd.Op != "<" {
			res.Effect = MaxEffect(res.Effect, Write)
			res.Details = append(res.Details, Detail{"Writes file", rd.Path})
		}
	}
	return res, nil
}

// Outside builds the plan for a command no table covers: always prompts, hued destructive, raw text shown.
func Outside(s Script, raw string) (Plan, error) {
	var notes []Note
	for _, stage := range s.Stages {
		for _, c := range stage {
			for _, a := range c.Argv {
				if strings.Contains(a, "{{") {
					return Plan{}, &Refusal{Code: "outside_template", Msg: "exec refused: {{variables}} resolve only in curl through the API tool, not in an unclassified command"}
				}
			}
			for _, n := range OutsideNotes(c.Argv) {
				if !slices.ContainsFunc(notes, func(o Note) bool { return o.Flag == n.Flag }) {
					notes = append(notes, n)
				}
			}
		}
	}
	return Plan{Effect: Destructive, Summary: "Run unclassified command", Prompt: true, Outside: true, Raw: raw, Notes: notes}, nil
}

// CheckDeclared refuses a declared effect lower than the classified one. A higher declaration is
// allowed; the card shows the classified effect.
func CheckDeclared(p Plan, declared Effect) error {
	if !declared.Valid() {
		return &Refusal{Code: "effect_invalid", Msg: fmt.Sprintf("exec refused: effect must be read, write or destructive, got %q", declared)}
	}
	if declared.rank() < p.Effect.rank() {
		return &Refusal{Code: "effect_mismatch", Msg: fmt.Sprintf("exec refused: declared effect %s but this command is %s (%s). Declare the real effect.", declared, p.Effect, p.Summary)}
	}
	return nil
}
