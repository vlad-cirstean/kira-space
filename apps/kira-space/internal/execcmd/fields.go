package execcmd

import (
	"slices"
	"strings"
	"unicode"
)

// fields.go: the approval card's typed fields. Built in the same walk as the token line, from the same scan
// events and masked argv, so the card never disagrees with what ran.

// FieldNone as a Flag.Field or Verb.Pos entry: no field, the header or another view already shows it.
const FieldNone = "-"

// Field is one labelled fact of a command: what the card shows instead of the command line.
type Field struct {
	ID     string       `json:"field"`           // camelCase, stable; testids and specs key on it
	Label  string       `json:"label"`           // English, from fieldLabels
	Group  string       `json:"group"`           // rank band: the card's layout role
	Shape  Shape        `json:"shape,omitempty"` // value structure of the first occurrence
	Values []FieldValue `json:"values"`
	head   bool         // action or positional before `--`: Result.Title reads these
	rank   Rank
	order  int // position inside the band: table order, never argv order
}

// FieldValue is one value of a field in argv order. No parts: a boolean flag that is on.
type FieldValue struct {
	Parts []Token `json:"parts"`
	Note  string  `json:"note,omitempty"`
	Tone  Tone    `json:"tone,omitempty"` // of Note
}

// camel turns `dry-run` into `dryRun`.
func camel(s string) string {
	var b strings.Builder
	up := false
	for _, r := range s {
		switch {
		case r == '-' || r == '_':
			up = true
		case up:
			b.WriteRune(unicode.ToUpper(r))
			up = false
		default:
			b.WriteRune(r)
		}
	}
	return b.String()
}

// fieldID is the field a table flag fills: its Field override, else its camelCased long name.
func fieldID(f Flag) string {
	if f.Field != "" {
		return f.Field
	}
	return camel(f.Long)
}

// gitFieldIDs overrides the field id of a git flag by canonical name, or `verb:canon` for one verb.
var gitFieldIDs = map[string]string{
	"D": "forceDelete", "r": "recursive", "x": "ignored", "d": "directories", "L": "lines", "e": "pattern",
	"b": "newBranch", "create": "newBranch", "unified": "contextLines", "cached": "staged",
	"status:branch": "branchInfo", "remote:v": "verbose",
}

func gitFieldID(key, canon string) string {
	if id, ok := gitFieldIDs[key+":"+canon]; ok {
		return id
	}
	if id, ok := gitFieldIDs[canon]; ok {
		return id
	}
	return camel(canon)
}

// fieldLabels holds the card's field names: English data like the flag notes.
var fieldLabels = map[string]string{
	"action": "Action", "command": "Command", "paths": "Paths", "writesTo": "Writes output to",
	"appendsTo": "Appends output to", "args": "Arguments", "kind": "Kind", "name": "Name", "resource": "Resource",
	"container": "Container", "image": "Image", "path": "Path", "revision": "Revision", "branch": "Branch",
	"tag": "Tag", "remote": "Remote", "number": "Number", "pullRequest": "Pull request", "issue": "Issue",
	"run": "Run", "workflow": "Workflow", "endpoint": "Endpoint", "all": "All", "force": "Force",
	"format": "Format", "since": "Since", "tail": "Last lines", "dryRun": "Dry run", "message": "Message",
	"delete": "Delete", "verbose": "Verbose", "stat": "Stat", "patch": "Patch", "nameOnly": "Names only",
	"porcelain": "Porcelain", "short": "Short", "labels": "Labels", "body": "Body", "title": "Title",
	"method": "Method",
	// kubectl
	"pod": "Pod", "namespace": "Namespace", "selector": "Selector", "output": "Output", "showLabels": "Show labels",
	"allNamespaces": "All namespaces", "containers": "Per container", "previous": "Previous container",
	"replicas": "Replicas", "toRevision": "To revision", "file": "File", "kustomization": "Kustomization",
	// docker
	"newTag": "New tag", "buildContext": "Build context", "filter": "Filter", "last": "Last",
	"timestamps": "Timestamps", "type": "Type", "noStream": "Single snapshot", "removeVolumes": "Remove volumes",
	"autoRemove": "Remove on exit", "detach": "Detached", "ports": "Ports", "env": "Environment",
	"mounts": "Mounts", "network": "Network", "workdir": "Working directory", "user": "User",
	"platform": "Platform", "pull": "Pull", "tags": "Tags", "dockerfile": "Dockerfile", "buildArg": "Build args",
	"buildTarget": "Build target", "noCache": "No cache",
	// gh
	"state": "State", "limit": "Limit", "author": "Author", "assignee": "Assignee", "base": "Base branch",
	"head": "Head branch", "json": "JSON fields", "comments": "Comments", "log": "Log", "logFailed": "Failed log",
	"job": "Job", "status": "Status", "draft": "Draft", "reviewers": "Reviewers", "addLabel": "Add labels",
	"removeLabel": "Remove labels", "addReviewer": "Add reviewers", "review": "Review",
	"mergeMethod": "Merge method", "deleteBranch": "Delete branch", "autoMerge": "Auto-merge",
	"skipPrompt": "Skip prompt", "failedOnly": "Failed jobs only", "ref": "Ref", "fields": "Fields", "host": "Host",
	"paginate": "All pages",
	// curl
	"followRedirects": "Follow redirects", "maxTime": "Time limit (s)", "maxFilesize": "Size limit (bytes)",
	// git
	"pattern": "Pattern", "source": "Source", "destination": "Destination", "stash": "Stash",
	"startPoint": "Start point", "refspec": "Refspec", "forceDelete": "Force delete", "recursive": "Recursive",
	"ignored": "Ignored files", "directories": "Directories", "lines": "Lines", "newBranch": "New branch",
	"contextLines": "Context lines", "oneline": "One line", "graph": "Graph", "firstParent": "First parent",
	"maxCount": "Max count", "grep": "Message pattern", "staged": "Staged", "wordDiff": "Word diff",
	"lineNumber": "Line numbers", "ignoreCase": "Ignore case", "filesWithMatches": "Files only",
	"wordRegexp": "Whole words", "abbrevRef": "Abbreviated ref", "showToplevel": "Top level",
	"modified": "Modified", "others": "Untracked", "excludeStandard": "Standard excludes", "always": "Always",
	"count": "Count", "summary": "Summary", "numbered": "Numbered", "update": "Tracked only",
	"noFf": "Merge commit", "squash": "Squash", "ffOnly": "Fast-forward only", "abort": "Abort",
	"continue": "Continue", "noEdit": "Keep message", "remotes": "Remotes", "showCurrent": "Current branch",
	"move": "Rename", "unsetUpstream": "Unset upstream", "noMerged": "Not merged", "setUpstreamTo": "Upstream",
	"contains": "Contains", "merged": "Merged", "list": "List", "annotate": "Annotated",
	"includeUntracked": "Include untracked", "prune": "Prune", "setUpstream": "Set upstream",
	"branchInfo": "Branch info",
}

func fieldLabel(id string) string {
	if l, ok := fieldLabels[id]; ok {
		return l
	}
	return id
}

// FieldIDs lists every field id any table can emit.
func FieldIDs() []string {
	set := map[string]bool{"action": true, "command": true, "paths": true, "writesTo": true, "appendsTo": true, "args": true}
	add := func(id string) {
		if id != FieldNone && id != "" {
			set[id] = true
		}
	}
	for _, e := range Entries() {
		r := e.Renderer
		for _, f := range r.Flags {
			add(fieldID(f))
		}
		for _, id := range r.Pos {
			add(id)
		}
		for _, v := range r.Verbs {
			for _, id := range v.Pos {
				add(id)
			}
		}
	}
	for key, t := range gitVerbFlags {
		for _, g := range t.groups {
			add(gitFieldID(key, g.canon))
		}
	}
	for _, id := range gitFieldIDs {
		add(id)
	}
	out := make([]string, 0, len(set))
	for id := range set {
		out = append(out, id)
	}
	slices.Sort(out)
	return out
}

// numberize marks all-digit value and arg parts as numbers.
func numberize(parts []Token) []Token {
	for i, p := range parts {
		if (p.Kind == KindValue || p.Kind == KindArg) && p.Text != "" && strings.Trim(p.Text, "0123456789") == "" {
			parts[i].Kind = KindNumber
		}
	}
	return parts
}

type fieldBuilder struct {
	pos  []string
	posN int
	list []*Field
	byID map[string]*Field
}

func newFieldBuilder(pos []string) *fieldBuilder {
	return &fieldBuilder{pos: pos, byID: map[string]*Field{}}
}

// get returns the field id, creating it with rank and order; the first occurrence keeps them.
func (b *fieldBuilder) get(id string, rank Rank, order int, head bool) *Field {
	if f, ok := b.byID[id]; ok {
		return f
	}
	f := &Field{ID: id, rank: rank, order: order, head: head}
	b.byID[id] = f
	b.list = append(b.list, f)
	return f
}

func (b *fieldBuilder) add(id string, rank Rank, order int, head bool, shape Shape, v FieldValue) {
	if id == FieldNone || id == "" {
		return
	}
	f := b.get(id, rank, order, head)
	if f.Shape == "" {
		f.Shape = shape
	}
	// One note per fact: a repeat of an earlier value's note keeps its tone only.
	if v.Note != "" && slices.ContainsFunc(f.Values, func(o FieldValue) bool { return o.Note == v.Note }) {
		v.Note = ""
	}
	f.Values = append(f.Values, v)
}

// action adds one verb word to the single action value.
func (b *fieldBuilder) action(word string) {
	f := b.get("action", rankAction, 0, true)
	p := Token{Text: word, Kind: KindVerb}
	if len(f.Values) == 0 {
		f.Values = []FieldValue{{Parts: []Token{p}}}
		return
	}
	f.Values[0].Parts = append(f.Values[0].Parts, p)
}

// positional adds the next positional to the field the verb's Pos names; the last entry repeats.
func (b *fieldBuilder) positional(text string, kind TokenKind, head bool) {
	id := "args"
	if n := len(b.pos); n > 0 {
		id = b.pos[min(b.posN, n-1)]
	}
	b.posN++
	shape, parts := Shape(""), textParts(text, kind)
	switch {
	case id == "kind" || id == "resource":
		shape, parts = ShapeKind, shapeParts(ShapeKind, text)
	case kind == KindPath:
		shape = ShapePath
	}
	b.add(id, RankSubject, b.posN-1, head, shape, FieldValue{Parts: numberize(parts)})
}

// flag adds one table flag occurrence; val is the masked value.
func (b *fieldBuilder) flag(r Renderer, f Flag, val, key string) {
	n := noteFor(r.Notes, f.Long, val, key)
	v := FieldValue{Parts: []Token{}, Note: n.Text, Tone: n.Tone}
	switch {
	case f.Choice:
		v.Parts = []Token{{Text: f.Long, Kind: KindValue}}
	case !f.isBool():
		v.Parts = numberize(shapeParts(f.Shape, val))
	}
	b.add(fieldID(f), f.Rank, slices.IndexFunc(r.Flags, func(x Flag) bool { return x.Long == f.Long }), false, f.Shape, v)
}

// gitFlag adds one git flag occurrence by canonical name.
func (b *fieldBuilder) gitFlag(r Renderer, key, canon, val string, valued bool) {
	n := noteFor(r.Notes, canon, val, key)
	v := FieldValue{Parts: []Token{}, Note: n.Text, Tone: n.Tone}
	if valued {
		v.Parts = numberize(textParts(val, KindValue))
	}
	b.add(gitFieldID(key, canon), gitRank(key, canon), gitOrder(key, canon), false, "", v)
}

// cmd adds one word of the command that runs inside (kubectl exec, docker run).
func (b *fieldBuilder) cmd(word string) {
	f := b.get("command", RankInput, -1, false)
	parts := textParts(word, KindCmd)
	if q := ShellQuote(word); q != word {
		parts = []Token{{Text: q, Kind: KindCmd}}
	}
	if len(f.Values) == 0 {
		f.Values = []FieldValue{{Parts: parts}}
		return
	}
	f.Values[0].Parts = append(f.Values[0].Parts, parts...)
}

// path adds one path after git's `--`.
func (b *fieldBuilder) path(word string) {
	b.add("paths", RankSubject, pathsOrder, false, ShapePath, FieldValue{Parts: textParts(word, KindPath)})
}

// redirectField is the field of one `>` or `>>`.
func redirectField(rd Redirect) (id string, v FieldValue) {
	id = "writesTo"
	if rd.Op == ">>" {
		id = "appendsTo"
	}
	return id, FieldValue{Parts: []Token{{Text: rd.As, Kind: KindPath}}}
}

// pathsOrder sorts git's paths after the positionals; redirectOrder sorts redirects after the other storage.
const (
	pathsOrder    = 1 << 10
	redirectOrder = 1 << 20
)

// band is the field's rank band: a scope or option field with an error-tone value moves into effect, so a
// danger flag sits visible, once, right after the input. Subjects and inputs stay (replicas 0, -X DELETE).
func (f Field) band() Rank {
	if f.rank != RankSubject && f.rank != RankInput && f.rank != rankAction && slices.ContainsFunc(f.Values, func(v FieldValue) bool { return v.Tone == ToneError }) {
		return RankEffect
	}
	return f.rank
}

// cmpFields orders fields: band, valued before valueless (a band's pills end it), then table order.
func cmpFields(x, y Field) int {
	if c := x.band().index() - y.band().index(); c != 0 {
		return c
	}
	if vx, vy := x.valued(), y.valued(); vx != vy {
		if vx {
			return -1
		}
		return 1
	}
	return x.order - y.order
}

// valued reports whether the field has a value to show: a flag that is on shows none.
func (f Field) valued() bool {
	return slices.ContainsFunc(f.Values, func(v FieldValue) bool { return len(v.Parts) > 0 })
}

// fields returns the fields in card order, labelled.
func (b *fieldBuilder) fields() []Field {
	out := make([]Field, 0, len(b.list))
	for _, f := range b.list {
		f.Label = fieldLabel(f.ID)
		f.Group = string(f.band())
		out = append(out, *f)
	}
	slices.SortStableFunc(out, cmpFields)
	return out
}
