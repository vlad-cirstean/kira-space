// Package connfiles keeps connections as config files in <home>/config/connections: the files are
// the source of truth, the connections table and mask rule rows a projection only this package
// writes. A password or URI stays out of the files; the file names a secret sealed in the app DB.
package connfiles

import (
	"reflect"
	"regexp"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/mask"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/configfs"
	"github.com/kirathecat/kira-studio/internal/palette"
)

const (
	NameMax            = 120
	PortMax            = 65535
	ThrottleMin        = 0.01
	ThrottleMax        = 1000
	PreconnectMax      = 2000
	PreconnectDelayMax = 300
	DescriptionMax     = 1000
)

const Ext = ".yaml"

const (
	ModeFields    = "fields"
	ModeURI       = "uri"
	ColorNone     = "none"
	McpRead       = "allow"
	McpWrite      = "prompt"
	McpDDL        = "deny"
	ReviewInherit = "inherit"
)

var (
	fileNameRe = regexp.MustCompile(`^[a-z0-9][a-z0-9-]{0,59}\.yaml$`)
	stemRe     = regexp.MustCompile(`^[a-z0-9][a-z0-9-]{0,59}$`)
)

// File is <stem>.yaml; keys equal to their default are not written.
type File struct {
	Name                 string         `json:"name"`
	Kind                 string         `json:"kind"`
	Color                string         `json:"color,omitempty"`
	ReadOnly             bool           `json:"read_only,omitempty"`
	Mode                 string         `json:"mode,omitempty"`
	Host                 string         `json:"host,omitempty"`
	Port                 int            `json:"port,omitempty"`
	Database             string         `json:"database,omitempty"`
	Username             string         `json:"username,omitempty"`
	Password             string         `json:"password,omitempty"`
	URI                  string         `json:"uri,omitempty"`
	Options              map[string]any `json:"options,omitempty"`
	Preconnect           *Preconnect    `json:"preconnect,omitempty"`
	AutoExplain          bool           `json:"auto_explain,omitempty"`
	ThrottlePerSec       float64        `json:"throttle_per_sec,omitempty"`
	ExplainThresholdRows int            `json:"explain_threshold_rows,omitempty"`
	MCP                  *MCP           `json:"mcp,omitempty"`
	Masks                []Mask         `json:"masks,omitempty"`
	MaskReview           *MaskReview    `json:"mask_review,omitempty"`
	Tree                 *Tree          `json:"tree,omitempty"`
	SchemaDDL            string         `json:"schema_ddl,omitempty"`
}

type Preconnect struct {
	Command  string `json:"command"`
	Sidecar  bool   `json:"sidecar,omitempty"`
	DelaySec int    `json:"delay_sec,omitempty"`
}

// MCP is what an AI client may do through the Studio MCP server.
type MCP struct {
	Enabled     bool   `json:"enabled,omitempty"`
	Description string `json:"description,omitempty"`
	Read        string `json:"read,omitempty"`
	Write       string `json:"write,omitempty"`
	DDL         string `json:"ddl,omitempty"`
	// Masked is browse_table's permission; absent follows Read.
	Masked      string `json:"masked,omitempty"`
	AutoExplain *bool  `json:"auto_explain,omitempty"`
	// Review is the result review per mode; absent is inherit.
	Review *McpReviewFile `json:"review,omitempty"`
	// StatementTimeoutSec is a pointer so 0 (off) survives omitempty.
	StatementTimeoutSec *int `json:"statement_timeout_sec,omitempty"`
	// Tables lists tables MCP statements may touch; absent is all.
	Tables *[]string `json:"tables,omitempty"`
}

// MaskReview withholds columns no rule masks and not in Columns from MCP results; no omitempty, so
// an empty list survives.
type MaskReview struct {
	Columns []string `json:"columns"`
}

type McpReviewFile struct {
	Read  string `json:"read,omitempty"`
	Write string `json:"write,omitempty"`
	DDL   string `json:"ddl,omitempty"`
	// Masked is browse_table's review.
	Masked string `json:"masked,omitempty"`
}

// Mask hides one column's values from the Studio MCP server; KeepHint and Correlate default true.
type Mask struct {
	Table     string `json:"table,omitempty"`
	Column    string `json:"column"`
	Kind      string `json:"kind"`
	KeepHint  *bool  `json:"keep_hint,omitempty"`
	Correlate *bool  `json:"correlate,omitempty"`
}

// Tree is the left panel's visibility for the connection.
type Tree struct {
	HiddenKinds []string `json:"hidden_kinds,omitempty"`
	HiddenPaths []string `json:"hidden_paths,omitempty"`
}

func orDefault(v, def string) string {
	if v == "" {
		return def
	}
	return v
}

func dedupe(in []string) []string {
	out := make([]string, 0, len(in))
	seen := map[string]bool{}
	for _, s := range in {
		if !seen[s] {
			seen[s] = true
			out = append(out, s)
		}
	}
	return out
}

func nilIfEmpty(s string) *string {
	if s == "" {
		return nil
	}
	return &s
}

func deref(p *string) string {
	if p == nil {
		return ""
	}
	return *p
}

func boolOr(p *bool, def bool) bool {
	if p == nil {
		return def
	}
	return *p
}

// nonDefault returns &v when v differs from def, else nil.
func nonDefault(v, def bool) *bool {
	if v == def {
		return nil
	}
	return &v
}

func (f File) EffectiveMode() string { return orDefault(f.Mode, ModeFields) }

// Fields is the file as the row's config columns; URI stays nil, never exposed.
func (f File) Fields() model.ConnectionFields {
	out := model.ConnectionFields{
		Name: f.Name, Kind: f.Kind, Color: palette.Normalize(orDefault(f.Color, ColorNone)), Mode: f.EffectiveMode(), ReadOnly: f.ReadOnly,
		Host: nilIfEmpty(f.Host), Database: nilIfEmpty(f.Database), Username: nilIfEmpty(f.Username),
		Options: map[string]any{}, AutoExplain: f.AutoExplain, ThrottlePerSec: f.ThrottlePerSec,
		ExplainThresholdRows: f.ExplainThresholdRows,
		McpReadMode:          McpRead, McpWriteMode: McpWrite, McpDdlMode: McpDDL, McpMaskedMode: model.McpMaskedInherit, McpAutoExplain: true, McpReview: model.McpReview{Read: ReviewInherit, Write: ReviewInherit, Ddl: ReviewInherit, Masked: ReviewInherit},
		McpStatementTimeoutSec: model.McpStatementTimeoutDefault,
	}
	if f.Port != 0 {
		p := f.Port
		out.Port = &p
	}
	for k, v := range f.Options {
		out.Options[k] = v
	}
	if p := f.Preconnect; p != nil {
		out.Preconnect = nilIfEmpty(p.Command)
		out.PreconnectSidecar, out.PreconnectDelaySec = p.Sidecar, p.DelaySec
	}
	if m := f.MCP; m != nil {
		out.McpEnabled, out.McpDescription = m.Enabled, m.Description
		out.McpReadMode, out.McpWriteMode, out.McpDdlMode = orDefault(m.Read, McpRead), orDefault(m.Write, McpWrite), orDefault(m.DDL, McpDDL)
		out.McpMaskedMode = orDefault(m.Masked, model.McpMaskedInherit)
		out.McpAutoExplain, out.McpReview = boolOr(m.AutoExplain, true), m.reviewFields()
		if m.StatementTimeoutSec != nil {
			out.McpStatementTimeoutSec = *m.StatementTimeoutSec
		}
		if m.Tables != nil {
			out.McpTables = dedupe(*m.Tables)
		}
	}
	out.MaskReviewOn = f.MaskReview != nil
	// Mask rules on a kind without masking keep MCP off. v0.5 minor bump: drop, and refuse such
	// masks in validation.
	if out.McpEnabled && len(f.Masks) > 0 && !mask.Applies(f.Kind) {
		out.McpEnabled, out.McpHeld = false, true
	}
	return out
}

// ReviewedColumns is the deduplicated reviewed entries, never nil.
func (f File) ReviewedColumns() []string {
	if f.MaskReview == nil {
		return []string{}
	}
	return dedupe(f.MaskReview.Columns)
}

// reviewFields is the per-mode review; absent is inherit.
func (m MCP) reviewFields() model.McpReview {
	r := m.Review
	if r == nil {
		r = &McpReviewFile{}
	}
	return model.McpReview{Read: orDefault(r.Read, ReviewInherit), Write: orDefault(r.Write, ReviewInherit), Ddl: orDefault(r.DDL, ReviewInherit), Masked: orDefault(r.Masked, ReviewInherit)}
}

// reviewFileOf writes non-inherit modes only; nil when all inherit.
func reviewFileOf(r model.McpReview) *McpReviewFile {
	out := McpReviewFile{}
	if r.Read != ReviewInherit {
		out.Read = r.Read
	}
	if r.Write != ReviewInherit {
		out.Write = r.Write
	}
	if r.Ddl != ReviewInherit {
		out.DDL = r.Ddl
	}
	if r.Masked != ReviewInherit {
		out.Masked = r.Masked
	}
	if out == (McpReviewFile{}) {
		return nil
	}
	return &out
}

func (m Mask) MaskFields() model.MaskRuleFields {
	return model.MaskRuleFields{
		TableName: orDefault(strings.TrimSpace(m.Table), "*"), ColumnName: strings.TrimSpace(m.Column), Kind: model.MaskKind(m.Kind),
		KeepHint: boolOr(m.KeepHint, true), Correlate: boolOr(m.Correlate, true) && m.Kind != string(model.MaskKindNumber),
	}
}

// MaskOf is a rule row as a file mask, leaving defaults out.
func MaskOf(f model.MaskRuleFields) Mask {
	table := f.TableName
	if table == "*" {
		table = ""
	}
	return Mask{Table: table, Column: f.ColumnName, Kind: string(f.Kind), KeepHint: nonDefault(f.KeepHint, true), Correlate: nonDefault(f.Correlate, true)}
}

// Visibility is the tree section as hidden sets, never nil.
func (f File) Visibility() model.TreeVisibility {
	v := model.EmptyVisibility()
	if f.Tree != nil {
		v.HiddenKinds = append(v.HiddenKinds, f.Tree.HiddenKinds...)
		v.HiddenPaths = append(v.HiddenPaths, f.Tree.HiddenPaths...)
	}
	return v
}

// TreeOf is the hidden sets as a tree section; nil when nothing is hidden.
func TreeOf(v model.TreeVisibility) *Tree {
	if len(v.HiddenKinds) == 0 && len(v.HiddenPaths) == 0 {
		return nil
	}
	return &Tree{HiddenKinds: v.HiddenKinds, HiddenPaths: v.HiddenPaths}
}

// FileOf builds the file of a stored connection; refs name the password and URI secrets.
func FileOf(c model.ConnectionFields, masks []model.MaskRuleFields, tree model.TreeVisibility, ddl, passwordRef, uriRef string) File {
	f := File{
		Name: c.Name, Kind: c.Kind, ReadOnly: c.ReadOnly, Host: deref(c.Host), Database: deref(c.Database),
		Username: deref(c.Username), Password: passwordRef, URI: uriRef, AutoExplain: c.AutoExplain,
		ThrottlePerSec: c.ThrottlePerSec, ExplainThresholdRows: c.ExplainThresholdRows, SchemaDDL: ddl, Tree: TreeOf(tree),
	}
	if c.Color != ColorNone {
		f.Color = c.Color
	}
	if c.Mode != ModeFields {
		f.Mode = c.Mode
	}
	if c.Port != nil {
		f.Port = *c.Port
	}
	if len(c.Options) > 0 {
		f.Options = c.Options
	}
	if c.Preconnect != nil && *c.Preconnect != "" {
		f.Preconnect = &Preconnect{Command: *c.Preconnect, Sidecar: c.PreconnectSidecar, DelaySec: c.PreconnectDelaySec}
	}
	m := MCP{
		Enabled: c.McpEnabled, Description: c.McpDescription, AutoExplain: nonDefault(c.McpAutoExplain, true),
	}
	if c.McpReadMode != McpRead {
		m.Read = c.McpReadMode
	}
	if c.McpWriteMode != McpWrite {
		m.Write = c.McpWriteMode
	}
	if c.McpDdlMode != McpDDL {
		m.DDL = c.McpDdlMode
	}
	if c.McpMaskedMode != model.McpMaskedInherit {
		m.Masked = c.McpMaskedMode
	}
	m.Review = reviewFileOf(c.McpReview)
	if c.McpStatementTimeoutSec != model.McpStatementTimeoutDefault {
		v := c.McpStatementTimeoutSec
		m.StatementTimeoutSec = &v
	}
	if c.McpTables != nil {
		tables := append([]string{}, c.McpTables...)
		m.Tables = &tables
	}
	if !reflect.DeepEqual(m, MCP{}) {
		f.MCP = &m
	}
	for _, r := range masks {
		f.Masks = append(f.Masks, MaskOf(r))
	}
	return f
}

// SecretName reads the name from a whole-value `${secret:name}` reference, else "".
func SecretName(ref string) string {
	refs, p := configfs.Refs(ref)
	if p != nil || len(refs) != 1 || refs[0].Kind != configfs.RefSecret || refs[0].Start != 0 || refs[0].End != len(ref) {
		return ""
	}
	return refs[0].Name
}

func RefOf(name string) string { return "${secret:" + name + "}" }

func FileName(stem string) string { return stem + Ext }

// StemOf strips the suffix and reports whether the rest is a valid stem.
func StemOf(file string) (string, bool) {
	stem, ok := strings.CutSuffix(file, Ext)
	return stem, ok && stemRe.MatchString(stem)
}
