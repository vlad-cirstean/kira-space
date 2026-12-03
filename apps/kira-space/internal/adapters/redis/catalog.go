package redis

import (
	"context"
	"regexp"
	"sort"
	"strconv"
	"strings"

	goredis "github.com/redis/go-redis/v9"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// Budgeted SCAN only: a fixed COUNT and round cap degrade to a partial listing.
const (
	scanCount     = 1000
	maxScanRounds = 200
)

var dbKeyspaceLineRE = regexp.MustCompile(`^db(\d+):keys=(\d+)`)
var dbNameRE = regexp.MustCompile(`^db(\d+)$`)

// listDatabases reads INFO keyspace's db<N>:keys=<M> lines, sorted numerically so db10 follows db2.
func listDatabases(ctx context.Context, primary *goredis.Client) ([]model.TreeNode, error) {
	info, err := primary.Info(ctx, "keyspace").Result()
	if err != nil {
		return nil, mapError(err)
	}
	var nodes []model.TreeNode
	indices := map[string]int{}
	for _, line := range strings.Split(info, "\n") {
		line = strings.TrimRight(line, "\r")
		m := dbKeyspaceLineRE.FindStringSubmatch(line)
		if m == nil {
			continue
		}
		index, _ := strconv.Atoi(m[1])
		keys, _ := strconv.ParseInt(m[2], 10, 64)
		name := "db" + m[1]
		plural := "s"
		if keys == 1 {
			plural = ""
		}
		detail := adapters.AbbreviateCount(keys) + " key" + plural
		indices[name] = index
		nodes = append(nodes, model.TreeNode{
			Kind: "database", Name: name,
			Path: model.EncodePath([]model.PathSegment{{Kind: "database", Name: name}}),
			// A key namespace is unbounded: the tree stops here; a Browse tab navigates it.
			HasChildren: false,
			Detail:      &detail,
		})
	}
	sort.Slice(nodes, func(i, j int) bool { return indices[nodes[i].Name] < indices[nodes[j].Name] })
	return nodes, nil
}

// dbIndexFromName parses a "db<N>" node name into N.
func dbIndexFromName(name string) (int, error) {
	m := dbNameRE.FindStringSubmatch(name)
	if m == nil {
		return 0, adapters.New(adapters.CodeNotFound, "not a redis database node: "+name, nil)
	}
	n, _ := strconv.Atoi(m[1])
	return n, nil
}

// scanner is the one *goredis.Client method listNamespaceChildren needs, so catalog_test.go can
// fake it.
type scanner interface {
	Scan(ctx context.Context, cursor uint64, match string, count int64) *goredis.ScanCmd
}

// escapeGlobPrefix backslash-escapes MATCH metacharacters (`* ? [ ] \`) so "a*b:" scans literally.
func escapeGlobPrefix(s string) string {
	var b strings.Builder
	b.Grow(len(s))
	for _, r := range s {
		switch r {
		case '*', '?', '[', ']', '\\':
			b.WriteByte('\\')
		}
		b.WriteRune(r)
	}
	return b.String()
}

// namespaceScanAccumulator collects one walk's nodes plus first-seen order, since map order is
// unstable.
type namespaceScanAccumulator struct {
	namespaceNodes map[string]model.TreeNode
	namespaceOrder []string
	keyNodes       map[string]model.TreeNode
	keyOrder       []string
}

// add classifies a SCANned key as namespace or leaf and merges it into acc.
func (acc *namespaceScanAccumulator) add(key, prefix, dbName string, namespaceSegments []string) {
	// Defensive: skip a MATCH result lacking the literal prefix, rather than panic.
	if !strings.HasPrefix(key, prefix) {
		return
	}
	rest := key[len(prefix):]
	sep := strings.IndexByte(rest, ':')
	if sep < 0 {
		if _, seen := acc.keyNodes[key]; !seen {
			acc.keyOrder = append(acc.keyOrder, key)
		}
		segments := make([]model.PathSegment, 0, len(namespaceSegments)+2)
		segments = append(segments, model.PathSegment{Kind: "database", Name: dbName})
		for _, s := range namespaceSegments {
			segments = append(segments, model.PathSegment{Kind: "namespace", Name: s})
		}
		segments = append(segments, model.PathSegment{Kind: "key", Name: key})
		acc.keyNodes[key] = model.TreeNode{
			Kind: "key", Name: key, Path: model.EncodePath(segments), HasChildren: false,
		}
		return
	}
	segment := rest[:sep]
	if _, seen := acc.namespaceNodes[segment]; seen {
		return
	}
	segments := make([]model.PathSegment, 0, len(namespaceSegments)+2)
	segments = append(segments, model.PathSegment{Kind: "database", Name: dbName})
	for _, s := range namespaceSegments {
		segments = append(segments, model.PathSegment{Kind: "namespace", Name: s})
	}
	segments = append(segments, model.PathSegment{Kind: "namespace", Name: segment})
	acc.namespaceNodes[segment] = model.TreeNode{
		Kind: "namespace", Name: segment, Path: model.EncodePath(segments), HasChildren: true,
	}
	acc.namespaceOrder = append(acc.namespaceOrder, segment)
}

// scanRound runs one SCAN round, merging keys into acc; returns the next cursor.
func scanRound(ctx context.Context, conn scanner, cursor uint64, matchPattern, prefix, dbName string, namespaceSegments []string, acc *namespaceScanAccumulator) (uint64, error) {
	keys, nextCursor, err := conn.Scan(ctx, cursor, matchPattern, scanCount).Result()
	if err != nil {
		return 0, mapError(err)
	}
	for _, key := range keys {
		acc.add(key, prefix, dbName, namespaceSegments)
	}
	return nextCursor, nil
}

// buildNamespaceNodes sorts acc into the ordered node list: namespaces first, then keys, each
// alphabetical.
func buildNamespaceNodes(acc namespaceScanAccumulator) []model.TreeNode {
	sort.Strings(acc.namespaceOrder)
	sort.Strings(acc.keyOrder)
	nodes := make([]model.TreeNode, 0, len(acc.namespaceOrder)+len(acc.keyOrder))
	for _, name := range acc.namespaceOrder {
		nodes = append(nodes, acc.namespaceNodes[name])
	}
	for _, name := range acc.keyOrder {
		nodes = append(nodes, acc.keyNodes[name])
	}
	return nodes
}

// listNamespaceChildren is the ':'-splitting SCAN walk; namespaceSegments rejoin into a scan
// prefix.
func listNamespaceChildren(ctx context.Context, conn scanner, dbName string, namespaceSegments []string, op *adapters.OpCtx) (adapters.TreeChildren, error) {
	prefix := ""
	if len(namespaceSegments) > 0 {
		prefix = strings.Join(namespaceSegments, ":") + ":"
	}
	matchPattern := escapeGlobPrefix(prefix) + "*"
	acc := namespaceScanAccumulator{
		namespaceNodes: map[string]model.TreeNode{},
		keyNodes:       map[string]model.TreeNode{},
	}

	var cursor uint64
	rounds := 0
	for {
		if err := adapters.CheckCancelled(ctx); err != nil {
			return adapters.TreeChildren{}, err
		}
		nextCursor, err := scanRound(ctx, conn, cursor, matchPattern, prefix, dbName, namespaceSegments, &acc)
		if err != nil {
			return adapters.TreeChildren{}, err
		}
		cursor = nextCursor
		rounds++
		if cursor == 0 || rounds >= maxScanRounds {
			break
		}
	}

	nodes := buildNamespaceNodes(acc)

	if cursor != 0 && rounds >= maxScanRounds {
		truncated := true
		return adapters.TreeChildren{Nodes: nodes, Truncated: &truncated}, nil
	}
	return adapters.TreeChildren{Nodes: nodes}, nil
}

// typer is the one *goredis.Client method keyTypes needs, so catalog_test.go can fake it.
type typer interface {
	Pipeline() goredis.Pipeliner
}

// groupByDB batches keys per db, carrying indices so KeyTypes keeps caller order.
func groupByDB(dbIndices []int) (order []int, byDB map[int][]int) {
	byDB = map[int][]int{}
	for i, dbIndex := range dbIndices {
		if _, seen := byDB[dbIndex]; !seen {
			order = append(order, dbIndex)
		}
		byDB[dbIndex] = append(byDB[dbIndex], i)
	}
	return order, byDB
}

// keyTypes is one pipelined TYPE round trip; a key deleted since SCAN replies "none".
func keyTypes(ctx context.Context, conn typer, keys []string) ([]string, error) {
	if len(keys) == 0 {
		return []string{}, nil
	}
	pipe := conn.Pipeline()
	cmds := make([]*goredis.StatusCmd, len(keys))
	for i, key := range keys {
		cmds[i] = pipe.Type(ctx, key)
	}
	// Exec errors only on a connection error; a missing key is "none".
	if _, err := pipe.Exec(ctx); err != nil {
		return nil, mapError(err)
	}
	out := make([]string, len(keys))
	for i, cmd := range cmds {
		t, err := cmd.Result()
		if err != nil {
			return nil, mapError(err)
		}
		out[i] = t
	}
	return out, nil
}
