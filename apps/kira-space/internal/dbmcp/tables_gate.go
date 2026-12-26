package dbmcp

import (
	"fmt"

	"github.com/modelcontextprotocol/go-sdk/mcp"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/tableref"
)

const tablesViewMax = 200

// allowListOf parses summary.McpTables: nil means all; a bad entry errors, so callers refuse.
func allowListOf(summary model.ConnectionSummary) (*tableref.Set, error) {
	if summary.McpTables == nil {
		return nil, nil
	}
	return tableref.NewSet(summary.Kind, summary.McpTables)
}

func badListResult(summary model.ConnectionSummary) (*mcp.CallToolResult, any, error) {
	return errResult(fmt.Sprintf("connection %q has a table allow list this app cannot read; fix it in the connection's MCP tab", summary.Name))
}

func limitedPrefix(summary model.ConnectionSummary) string {
	return fmt.Sprintf("connection %q limits browsing to listed tables", summary.Name)
}

// allowedPath reports whether a tree path may be read under set; at or below a relation needs it
// listed.
func allowedPath(summary model.ConnectionSummary, set *tableref.Set, path string, requireRelation bool) string {
	if set == nil {
		return ""
	}
	p, err := model.DecodePath(summary.ID, path)
	if err != nil {
		return fmt.Sprintf("%s, and this path could not be read", limitedPrefix(summary))
	}
	ref, ok := tableref.FromPath(summary.Kind, p.Segments)
	if !ok {
		if requireRelation {
			return fmt.Sprintf("%s; this path is not a listed table", limitedPrefix(summary))
		}
		return ""
	}
	if !set.Allows(ref) {
		return fmt.Sprintf("%s; not listed: %s. list shows the tables field.", limitedPrefix(summary), tableref.Format(summary.Kind, ref))
	}
	return ""
}

// listedKeys drops foreign keys to and from unlisted tables, whose names they would show. meta's
// slices may be cached, so kept entries go into new ones.
func listedKeys(summary model.ConnectionSummary, set *tableref.Set, meta model.ObjectMeta) model.ObjectMeta {
	if set == nil {
		return meta
	}
	listed := func(keys []model.ForeignKeyMeta) []model.ForeignKeyMeta {
		out := make([]model.ForeignKeyMeta, 0, len(keys))
		for _, k := range keys {
			p, err := model.DecodePath(summary.ID, k.ReferencedPath)
			if err != nil {
				continue
			}
			if ref, ok := tableref.FromPath(summary.Kind, p.Segments); ok && set.Allows(ref) {
				out = append(out, k)
			}
		}
		return out
	}
	meta.ForeignKeys, meta.ReferencedBy = listed(meta.ForeignKeys), listed(meta.ReferencedBy)
	return meta
}

// filterNodes drops disallowed relation nodes, and nodes whose path maps to no relation.
func filterNodes(summary model.ConnectionSummary, set *tableref.Set, nodes []model.TreeNode) []model.TreeNode {
	if set == nil {
		return nodes
	}
	out := make([]model.TreeNode, 0, len(nodes))
	for _, n := range nodes {
		if tableref.IsRelationKind(n.Kind) {
			p, err := model.DecodePath(summary.ID, n.Path)
			if err != nil {
				continue
			}
			ref, ok := tableref.FromPath(summary.Kind, p.Segments)
			if !ok || !set.Allows(ref) {
				continue
			}
		}
		out = append(out, n)
	}
	return out
}

// filterRelations drops disallowed relations under path; a wrong-shaped path drops all.
func filterRelations(summary model.ConnectionSummary, set *tableref.Set, path string, rels []model.RelationColumns) []model.RelationColumns {
	if set == nil {
		return rels
	}
	p, err := model.DecodePath(summary.ID, path)
	if err != nil {
		return []model.RelationColumns{}
	}
	out := make([]model.RelationColumns, 0, len(rels))
	for _, r := range rels {
		segs := append(append([]model.PathSegment{}, p.Segments...), model.PathSegment{Kind: r.Kind, Name: r.Name})
		ref, ok := tableref.FromPath(summary.Kind, segs)
		if ok && len(segs) == containerDepth(summary.Kind)+1 && set.Allows(ref) {
			out = append(out, r)
		}
	}
	return out
}

// containerDepth is how many path segments the container of a relation has.
func containerDepth(kind string) int {
	if kind == "postgres" {
		return 2
	}
	return 1
}

// allowedTablesView is list' tables field.
type allowedTablesView struct {
	All   bool     `json:"all"`
	Names []string `json:"names"`
	More  int      `json:"more,omitempty"`
}

func tablesView(summary model.ConnectionSummary) *allowedTablesView {
	set, err := allowListOf(summary)
	if set == nil && err == nil {
		return &allowedTablesView{All: true, Names: []string{}}
	}
	if err != nil {
		return &allowedTablesView{Names: []string{}}
	}
	names := set.Entries()
	v := &allowedTablesView{Names: names}
	if len(names) > tablesViewMax {
		v.Names = names[:tablesViewMax]
		v.More = len(names) - tablesViewMax
	}
	if v.Names == nil {
		v.Names = []string{}
	}
	return v
}

// filterMaskRules drops rules naming an unlisted table, whose name the list would otherwise show.
func filterMaskRules(set *tableref.Set, rules []model.MaskRule) []model.MaskRule {
	if set == nil {
		return rules
	}
	out := make([]model.MaskRule, 0, len(rules))
	for _, r := range rules {
		if r.TableName == "*" || set.AllowsName(r.TableName) {
			out = append(out, r)
		}
	}
	return out
}
