package queryplan

import (
	"fmt"
	"sort"
	"strings"
)

// commaFormat renders a whole-number count thousands-grouped, like JS toLocaleString().
func commaFormat(n float64) string {
	whole := int64(n)
	s := fmt.Sprintf("%d", whole)
	neg := false
	if whole < 0 {
		neg = true
		s = s[1:]
	}
	var out []byte
	for i, c := range []byte(s) {
		if i > 0 && (len(s)-i)%3 == 0 {
			out = append(out, ',')
		}
		out = append(out, c)
	}
	if neg {
		return "-" + string(out)
	}
	return string(out)
}

// pushWideScanIssueTo is pushWideScanIssue over a bare *[]Issue: clickhouse.go's builder is not yet
// a Node.
func pushWideScanIssueTo(issues *[]Issue, label string, rows float64, thresholdRows int) {
	if rows < float64(thresholdRows) {
		return
	}
	*issues = append(*issues, Issue{
		Severity: "warn",
		Code:     "wide-scan",
		Message:  fmt.Sprintf("%s is estimated to read %s %s.", label, commaFormat(rows), rowNoun(rows)),
	})
}

// pushWideScanIssue flags any scan-type node whose row estimate meets or exceeds the threshold.
func pushWideScanIssue(node *Node, rows float64, thresholdRows int) {
	pushWideScanIssueTo(&node.Issues, node.Label, rows, thresholdRows)
}

// tableLabel names a table-level node ("Full scan on t", bare name); MySQL and MariaDB agree here.
func tableLabel(name, accessType *string) string {
	label := "?"
	if name != nil {
		label = *name
	}
	if accessType != nil && *accessType == "ALL" {
		return fmt.Sprintf("Full scan on %s", label)
	}
	if accessType != nil {
		return fmt.Sprintf("%s access on %s", *accessType, label)
	}
	return label
}

// pushIndexIssues pushes the full-scan and unused-index pair MySQL and MariaDB share.
func pushIndexIssues(node *Node, relation string, accessType *string, possibleKeys []string, key *string) {
	if accessType != nil && *accessType == "ALL" {
		node.Issues = append(node.Issues, Issue{
			Severity: "warn", Code: "full-scan",
			Message: fmt.Sprintf("Full table scan on “%s”. No index was used.", relation),
		})
	}
	if len(possibleKeys) > 0 && key == nil {
		node.Issues = append(node.Issues, Issue{
			Severity: "warn", Code: "unused-index",
			Message: fmt.Sprintf("“%s” has an index (%s) the planner didn’t choose.", relation, strings.Join(possibleKeys, ", ")),
		})
	}
}

// maxEstimatedRows is the widest scan-node read, taking bare row counts not nodes (see plan.go).
func maxEstimatedRows(scans []float64) *float64 {
	if len(scans) == 0 {
		return nil
	}
	max := scans[0]
	for _, rows := range scans[1:] {
		if rows > max {
			max = rows
		}
	}
	return &max
}

// rollupIssues collects every node's issues, depth-first, into one deduplicated, ordered list.
func rollupIssues(root *Node) []Issue {
	seen := map[string]bool{}
	out := make([]Issue, 0)
	var visit func(n *Node)
	visit = func(n *Node) {
		for _, issue := range n.Issues {
			key := issue.Severity + ":" + issue.Code + ":" + issue.Message
			if seen[key] {
				continue
			}
			seen[key] = true
			out = append(out, issue)
		}
		for i := range n.Children {
			visit(&n.Children[i])
		}
	}
	visit(root)
	return out
}

// isOverThreshold is strictly the row-count threshold.
func isOverThreshold(estimatedRowsRead *float64, thresholdRows int) bool {
	return estimatedRowsRead != nil && *estimatedRowsRead >= float64(thresholdRows)
}

// sortMetricsByLabel sorts untyped metrics by label, as Go maps are unordered (plan.go).
func sortMetricsByLabel(metrics []Metric) []Metric {
	sort.Slice(metrics, func(i, j int) bool { return metrics[i].Label < metrics[j].Label })
	return metrics
}

// rowNoun matches the catalog's one/other plural split for "row".
func rowNoun(n float64) string {
	if n == 1 {
		return "row"
	}
	return "rows"
}
