package proof

import (
	"errors"
	"fmt"
	"strings"
)

// Mermaid block limits. The window renders the text, so these bound its layout cost.
const (
	maxMermaidBlockBytes = 20_000
	maxMermaidBlockLines = 1_000
)

// mermaidTypes are the header keywords a mermaid block may start with. Beta, plugin and
// icon-loading types are left out, except the chart types the markdown view teaches.
var mermaidTypes = []string{
	"flowchart", "graph", "sequenceDiagram", "classDiagram", "stateDiagram", "stateDiagram-v2",
	"erDiagram", "gantt", "journey", "gitGraph", "mindmap", "timeline",
	"pie", "xychart-beta", "xychart",
}

// checkMermaid validates one mermaid block's source (LF-normalised, control-free). Its error text
// completes a sentence the caller starts.
func checkMermaid(src string) error {
	if len(src) < 1 || len(src) > maxMermaidBlockBytes {
		return fmt.Errorf("must be 1-%d bytes", maxMermaidBlockBytes)
	}
	lines := strings.Split(src, "\n")
	if len(lines) > maxMermaidBlockLines {
		return fmt.Errorf("holds %d lines; the limit is %d", len(lines), maxMermaidBlockLines)
	}
	first := ""
	for _, l := range lines {
		if t := strings.TrimSpace(l); t != "" && !strings.HasPrefix(t, "%%") {
			first = t
			break
		}
	}
	if first == "---" {
		return errors.New("front matter is not allowed; put the title in description")
	}
	typ := strings.FieldsFunc(first, func(r rune) bool { return r == ' ' || r == '\t' || r == ';' })
	if len(typ) == 0 || !contains(mermaidTypes, typ[0]) {
		return fmt.Errorf("must start with one of %s", strings.Join(mermaidTypes, ", "))
	}
	if strings.Contains(src, "%%{") {
		return errors.New("%%{...}%% directives are not allowed")
	}
	for _, l := range lines {
		if strings.HasPrefix(strings.TrimSpace(l), "click ") {
			return errors.New("click lines are not allowed")
		}
	}
	if low := strings.ToLower(src); strings.Contains(low, "url(") || strings.Contains(low, "@import") {
		return errors.New("CSS url() and @import are not allowed")
	}
	return nil
}

func contains(list []string, s string) bool {
	for _, v := range list {
		if v == s {
			return true
		}
	}
	return false
}
