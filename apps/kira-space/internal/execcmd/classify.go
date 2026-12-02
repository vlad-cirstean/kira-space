package execcmd

import (
	"errors"
	"fmt"
	"slices"
	"strings"
)

// Plan is a classified Script.
type Plan struct {
	Effect Effect     `json:"effect"`
	Stages [][]Result `json:"stages"`
	// Prompt: ask the owner even when a cluster allows reads without asking.
	Prompt bool `json:"prompt,omitempty"`
	// Outside: not classified; the card shows Raw.
	Outside bool   `json:"outside,omitempty"`
	Raw     string `json:"raw,omitempty"` // the agent's text, verbatim: the approval, rules and audit use it
	// View is Raw as the card draws it: the command's argv, formatted and highlighted. Display only.
	View *View `json:"view,omitempty"`
	// Notes are consequence notes found lexically on an outside command's registered binaries.
	Notes []Note `json:"notes,omitempty"`
}

// outsideTitle is the plan title of a command no table covers.
const outsideTitle = "Run unclassified command"

// Title names the plan for the owner's router line: the command's own title, or outsideTitle.
func (p Plan) Title() string {
	if p.Outside || len(p.Stages) == 0 || len(p.Stages[0]) == 0 {
		return outsideTitle
	}
	return p.Stages[0][0].Title()
}

// Classify renders each command and combines them: the plan's effect is the maximum over stages.
func Classify(s Script, rc RenderCtx) (Plan, error) {
	plan := Plan{Effect: Read}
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
		}
		plan.Stages = append(plan.Stages, out)
	}
	return plan, nil
}

// binaryNames lists the binaries exec runs.
func binaryNames() string {
	es := Entries()
	names := make([]string, len(es))
	for i, e := range es {
		names[i] = e.Binary
	}
	return strings.Join(names, ", ")
}

func renderCmd(c Cmd, rc RenderCtx) (Result, error) {
	ent, ok := Lookup(c.Argv[0])
	if !ok {
		return Result{}, &Refusal{Code: "unknown_binary", Msg: fmt.Sprintf("binary %q is not supported; exec runs %s", c.Argv[0], binaryNames()), Escapable: true}
	}
	res, err := ent.Render(c.Argv, rc)
	if err != nil {
		var ref *Refusal
		if errors.As(err, &ref) && ref.Escapable && ref.Form == "" {
			ref.Form = verbNames(ent.Renderer) // refused before a verb matched
		}
		return Result{}, err
	}
	for _, rd := range c.Redirects {
		res.Redirs = append(res.Redirs, rd)
		res.Effect = MaxEffect(res.Effect, Write)
	}
	return res, nil
}

// Outside builds the plan for a command no table covers: always prompts, hued destructive, raw text shown.
func Outside(s Script, raw string) (Plan, error) {
	var notes []Note
	var view *View
	for _, stage := range s.Stages {
		for _, c := range stage {
			if view == nil {
				v := OutsideView(c)
				view = &v
			}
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
	return Plan{Effect: Destructive, Prompt: true, Outside: true, Raw: raw, View: view, Notes: notes}, nil
}

// CheckDeclared refuses a declared effect lower than the classified one. A higher declaration is
// allowed; the card shows the classified effect.
func CheckDeclared(p Plan, declared Effect) error {
	if !declared.Valid() {
		return &Refusal{Code: "effect_invalid", Msg: fmt.Sprintf("exec refused: effect must be read, write or destructive, got %q", declared)}
	}
	if declared.rank() < p.Effect.rank() {
		what := p.Title()
		if p.Outside {
			what = "an outsideSubset command"
		}
		return &Refusal{Code: "effect_mismatch", Msg: fmt.Sprintf("exec refused: %s is %s, not %s. Resend with effect %s.", what, p.Effect, declared, p.Effect)}
	}
	return nil
}
