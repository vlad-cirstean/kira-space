package ade

import (
	"fmt"
	"strings"

	"github.com/kirathecat/kira-studio/internal/agentmcp"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/taskfiles"
)

// submitSession is the files session of a state call; a step agent's draft step is its own rail
// step.
func (b *TaskBoard) submitSession(call agentmcp.SpaceCall) detailsSession {
	s := detailsSession{key: cmpNonEmpty(call.SessionID, call.RunID), role: taskfiles.RoleStep}
	if call.Role == agentmcp.RoleOrchestrator {
		s.role = taskfiles.RoleOrchestrator
		return s
	}
	if v, err := b.timelineOf(call.TaskID); err == nil {
		s.step = b.ownStep(call, v)
	}
	return s
}

// submitReply is the count line, then one line per changed or refused file.
func submitReply(res taskfiles.Result) string {
	c := res.Counts()
	var sb strings.Builder
	fmt.Fprintf(&sb, "accepted %d, pending user %d, invalid %d", c.Accepted, c.Pending, c.Invalid)
	for _, f := range res.Files {
		if f.Status == taskfiles.StatusUnchanged || f.Status == taskfiles.StatusIgnored {
			continue
		}
		if f.Proof != nil && proofLine(&sb, f) {
			continue
		}
		fmt.Fprintf(&sb, "\n%s: %s", f.Path, f.Status)
		if f.Message != "" {
			sb.WriteString(": " + f.Message)
		}
	}
	return sb.String()
}

// proofLine writes a proof result's unit line plus one line per problem; false when only the plain
// per-file line applies.
func proofLine(sb *strings.Builder, f taskfiles.FileResult) bool {
	p := f.Proof
	folder := "proofs/" + p.Slug + "/"
	switch f.Status {
	case taskfiles.StatusInvalid:
		if len(p.Problems) == 0 {
			return false
		}
		fmt.Fprintf(sb, "\n%s: invalid, %d %s (lines follow)", folder, len(p.Problems), proofPlural(len(p.Problems), "problem"))
		for _, l := range p.Problems {
			sb.WriteString("\n" + l)
		}
		return true
	case taskfiles.StatusPending:
		if p.Changed != nil && len(p.Changed.Fields) == 1 && p.Changed.Fields[0] == "delete" {
			fmt.Fprintf(sb, "\n%s: pending user, delete of %q", folder, p.Name)
			return true
		}
		fmt.Fprintf(sb, "\n%s: pending user, change to %q: %s", folder, p.Name, changeText(p.Changed))
		return true
	case taskfiles.StatusAccepted:
		if p.New {
			steps := make([]string, len(p.Steps))
			for i, st := range p.Steps {
				steps[i] = fmt.Sprintf("%s (%s)", st.ID, st.View)
			}
			fmt.Fprintf(sb, "\n%s: accepted, new proof %q: %s; %d %s", folder, p.Name, strings.Join(steps, ", "), p.Counts.Steps, proofPlural(p.Counts.Steps, "step"))
			if p.Counts.Images > 0 {
				fmt.Fprintf(sb, ", %d %s", p.Counts.Images, proofPlural(p.Counts.Images, "image"))
			}
			if p.Counts.DataFiles > 0 {
				fmt.Fprintf(sb, ", %d data %s", p.Counts.DataFiles, proofPlural(p.Counts.DataFiles, "file"))
			}
			return true
		}
		if p.Changed != nil {
			fmt.Fprintf(sb, "\n%s: accepted, change to %q: %s", folder, p.Name, changeText(p.Changed))
			return true
		}
		fmt.Fprintf(sb, "\n%s: accepted, deleted %q", folder, p.Name)
		return true
	}
	return false
}

func proofPlural(n int, word string) string {
	if n == 1 {
		return word
	}
	return word + "s"
}

func changeText(c *taskfiles.ProofChanged) string {
	if c == nil {
		return "no change"
	}
	var parts []string
	for _, id := range c.Changed {
		parts = append(parts, id+" changed")
	}
	for _, id := range c.Added {
		parts = append(parts, id+" added")
	}
	for _, id := range c.Removed {
		parts = append(parts, id+" removed")
	}
	for _, f := range c.Fields {
		parts = append(parts, f+" changed")
	}
	return strings.Join(parts, ", ")
}
