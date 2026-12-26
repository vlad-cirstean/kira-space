package dbmcp

import (
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// modes is one connection's MCP permission words, each deny/allow/prompt; masked is browse_table's,
// inherit resolved to read's.
type modes struct{ read, write, ddl, masked string }

// reviewResolver maps a review setting to held or not; inherit follows the app setting once per
// resolver.
func reviewResolver(appLeaf func() bool) func(string) bool {
	var app, read bool
	return func(v string) bool {
		switch v {
		case "review":
			return true
		case "send":
			return false
		}
		if !read {
			app, read = appLeaf(), true
		}
		return app
	}
}

func (s *Server) dbReviewResolver() func(string) bool { return reviewResolver(s.cfg.PreviewResponses) }

// reviewFor reports whether a result is held: the declared mode's or the detected class's setting,
// so a weaker declared mode never skips review.
func (s *Server) reviewFor(c model.ConnectionSummary, mode string, class adapters.OpClass) bool {
	if mode == modeMasked {
		return s.reviewForMode(c, mode)
	}
	held := s.dbReviewResolver()
	if held(c.McpReview.For(mode)) {
		return true
	}
	if class == adapters.ClassUnknown {
		return held(c.McpReview.Read) || held(c.McpReview.Write) || held(c.McpReview.Ddl)
	}
	return held(c.McpReview.For(classMode(class)))
}

// reviewForMode reports whether mode's own setting holds its results; browse_table uses it alone,
// having no agent SQL that could look stronger.
func (s *Server) reviewForMode(c model.ConnectionSummary, mode string) bool {
	return s.dbReviewResolver()(c.McpReview.For(mode))
}

// reviewView is list' reviewResults: which modes hold their results for the user.
type reviewView struct {
	Read  bool `json:"read"`
	Write bool `json:"write"`
	DDL   bool `json:"ddl"`
	// Masked is browse_table's.
	Masked bool `json:"masked"`
}

func (s *Server) reviewViewOf(c model.ConnectionSummary) reviewView {
	held := s.dbReviewResolver()
	return reviewView{
		Read: held(c.McpReview.Read), Write: held(c.McpReview.Write), DDL: held(c.McpReview.Ddl),
		Masked: held(c.McpReview.Masked),
	}
}

// gated is a connection as the gates see it: restricted (table list, column review or mask rules)
// means browse_table only; masked means it has mask rules.
type gated struct {
	model.ConnectionSummary
	restricted bool
	masked     bool
}

// gate is the only way to a gated value. A failed rule read counts as masked, so restricted.
func (s *Server) gate(c model.ConnectionSummary) gated {
	rules, err := s.cfg.MaskRules.List(c.ID)
	masked := err != nil || len(rules) > 0
	return gated{ConnectionSummary: c, restricted: masked || c.McpTables != nil || c.MaskReviewOn, masked: masked}
}

// modesOf reads c's own MCP permission fields. An inherit masked value follows read, except on a
// MongoDB connection with mask rules: documents open only on the user's own browse setting.
func modesOf(c gated) modes {
	m := modes{read: c.McpReadMode, write: c.McpWriteMode, ddl: c.McpDdlMode, masked: c.McpMaskedMode}
	if m.masked == "" || m.masked == model.McpMaskedInherit {
		m.masked = m.read
		if c.masked && c.Kind == "mongodb" {
			m.masked = "deny"
		}
	}
	return m
}

// strictnessRank orders modes by permissiveness: deny, then prompt, then allow, so the strictest
// has the lowest rank.
var strictnessRank = map[string]int{"deny": 0, "prompt": 1, "allow": 2}

// strictestOf returns the strictest of the three modes: an unclassifiable statement must never be
// easier to run than its worst case.
func (m modes) strictestOf() string {
	strictest := m.read
	for _, other := range []string{m.write, m.ddl} {
		if strictnessRank[other] < strictnessRank[strictest] {
			strictest = other
		}
	}
	return strictest
}

// verdictFor returns the mode governing class; ClassUnknown gets the strictest of the three.
func verdictFor(m modes, class adapters.OpClass) string {
	switch class {
	case adapters.ClassRead:
		return m.read
	case adapters.ClassWrite:
		return m.write
	case adapters.ClassDDL:
		return m.ddl
	default:
		return m.strictestOf()
	}
}

// Declared run_query modes plus browse_table's masked read; masked gates only browse_table.
const (
	modeRead   = "read"
	modeWrite  = "write"
	modeDDL    = "ddl"
	modeMasked = "masked"
)

// browseKinds have a structured browse: the shared relational builder plus ClickHouse's; mirrors
// the shared BROWSE_KINDS.
var browseKinds = map[string]bool{"postgres": true, "mysql": true, "mariadb": true, "sqlite": true, "clickhouse": true}

// HasBrowse reports whether kind supports browse_table.
func HasBrowse(kind string) bool { return browseKinds[kind] }

var queryModes = []string{modeRead, modeWrite, modeDDL}

var modeRank = map[string]int{modeRead: 0, modeWrite: 1, modeDDL: 2}

// classRank is a statement class's rank; unknown sits above write, so it passes only under ddl.
func classRank(class adapters.OpClass) int {
	switch class {
	case adapters.ClassRead:
		return modeRank[modeRead]
	case adapters.ClassWrite:
		return modeRank[modeWrite]
	case adapters.ClassDDL:
		return modeRank[modeDDL]
	default:
		return modeRank[modeWrite] + 1
	}
}

// classMode names the mode a statement class needs; unknown needs ddl.
func classMode(class adapters.OpClass) string {
	switch class {
	case adapters.ClassRead:
		return modeRead
	case adapters.ClassWrite:
		return modeWrite
	default:
		return modeDDL
	}
}

// writeConsoleKinds have a console that can change data or schema; kafka, s3 and sqs have none.
var writeConsoleKinds = map[string]bool{
	"postgres": true, "mysql": true, "mariadb": true, "sqlite": true,
	"clickhouse": true, "mongodb": true, "redis": true,
}

// HasWriteConsole reports whether kind can run write or ddl statements.
func HasWriteConsole(kind string) bool { return writeConsoleKinds[kind] }

// enforcementOf names what backs mode read for kind: session (the engine refuses writes on the
// lane), app (Kira's own check) or none.
func enforcementOf(kind string) string {
	switch kind {
	case "postgres", "mysql", "mariadb", "sqlite", "clickhouse":
		return "session"
	case "mongodb", "redis":
		return "app"
	}
	return "none"
}

type modeAccess struct {
	Allowed  bool   `json:"allowed"`
	Approval bool   `json:"approval"`
	Reason   string `json:"reason,omitempty"`
}

type connectionAccess struct {
	Read  modeAccess `json:"read"`
	Write modeAccess `json:"write"`
	DDL   modeAccess `json:"ddl"`
	// Masked is browse_table's access; Summary lists run_query modes only.
	Masked  modeAccess `json:"masked"`
	Summary string     `json:"summary"`
}

func (a connectionAccess) of(mode string) modeAccess {
	switch mode {
	case modeWrite:
		return a.Write
	case modeDDL:
		return a.DDL
	case modeMasked:
		return a.Masked
	}
	return a.Read
}

const restrictedReason = "restricted connection; read rows with browse_table"

// accessOf is the one place permissions, read-only flag and kind become per-mode access; list and
// every gate read it.
func accessOf(c gated) connectionAccess {
	m := modesOf(c)
	one := func(mode, configured string) modeAccess {
		switch {
		case mode != modeRead && c.ReadOnly:
			return modeAccess{Reason: "read-only connection"}
		case mode != modeRead && !HasWriteConsole(c.Kind):
			return modeAccess{Reason: "no write console"}
		}
		switch configured {
		case "allow":
			return modeAccess{Allowed: true}
		case "prompt":
			return modeAccess{Allowed: true, Approval: true}
		}
		return modeAccess{Reason: "permission denied"}
	}
	a := connectionAccess{Read: one(modeRead, m.read), Write: one(modeWrite, m.write), DDL: one(modeDDL, m.ddl)}
	if c.restricted {
		denied := modeAccess{Reason: restrictedReason}
		a.Read, a.Write, a.DDL = denied, denied, denied
	}
	// A read: neither read_only nor the write console matters, only the kind's browse support.
	if HasBrowse(c.Kind) {
		a.Masked = one(modeRead, m.masked)
	} else {
		a.Masked = modeAccess{Reason: "no structured browse"}
	}
	// The agent reads this payload before any tool schema, so a bare denial reads as "no reads at
	// all".
	if !a.Read.Allowed && a.Read.Reason == "permission denied" && a.Masked.Allowed {
		a.Read.Reason = "permission denied; read rows with browse_table (access.masked)"
	}
	var parts []string
	for _, mode := range queryModes {
		ma := a.of(mode)
		switch {
		case ma.Approval:
			parts = append(parts, mode+" (approval)")
		case ma.Allowed:
			parts = append(parts, mode)
		}
	}
	a.Summary = "none"
	switch {
	case len(parts) > 0:
		a.Summary = strings.Join(parts, ", ")
	case c.restricted && a.Masked.Allowed:
		a.Summary = "browse only"
	}
	return a
}

// modeVerdict gates a declared mode: only the mode's own permission decides, never the statement
// text.
func modeVerdict(c gated, mode string) string {
	ma := accessOf(c).of(mode)
	switch {
	case !ma.Allowed:
		return "deny"
	case ma.Approval:
		return "prompt"
	}
	return "allow"
}
