package connfiles

import (
	"fmt"
	"log/slog"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/mask"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/configfs"
	"github.com/kirathecat/kira-studio/internal/kiraschema"
	"github.com/kirathecat/kira-studio/internal/sqlb"
)

// The upgrade turned the query modes off on restricted connections (migration 0153). The row's
// mcp_queries_hold says how far that got. v0.5 minor bump: drop this file.
const (
	holdNone = iota
	// holdPending: the file still has a query mode on, so the row overrides it.
	holdPending
	// holdNotice: the file says deny; the user has not seen the notice yet.
	holdNotice
)

func restricted(f File) bool {
	return len(f.Masks) > 0 || f.MaskReview != nil || f.MCP != nil && f.MCP.Tables != nil
}

func queriesOn(c model.ConnectionFields) bool {
	return c.McpReadMode != "deny" || c.McpWriteMode != "deny" || c.McpDdlMode != "deny"
}

// heldModes turns f's query modes off. Browse followed read, so it keeps that word, except on
// MongoDB with mask rules: masked reads were refused there, so it stays closed.
func heldModes(f File, c model.ConnectionFields) model.ConnectionFields {
	if c.McpMaskedMode == model.McpMaskedInherit && (f.Kind != "mongodb" || len(f.Masks) == 0) {
		c.McpMaskedMode = c.McpReadMode
	}
	c.McpReadMode, c.McpWriteMode, c.McpDdlMode = "deny", "deny", "deny"
	return c
}

// holdStep moves a row's hold for the file f, overriding fields while the hold is pending. Query
// modes the user writes after the file says deny end the hold.
func holdStep(hold int, f File, fields *model.ConnectionFields) int {
	switch hold {
	case holdPending:
		if !restricted(f) || !mask.Applies(f.Kind) {
			return holdNone
		}
		if !queriesOn(*fields) {
			return holdNotice
		}
		*fields = heldModes(f, *fields)
	case holdNotice:
		if queriesOn(*fields) {
			return holdNone
		}
	}
	return hold
}

// heldSets are the edits that make f say what heldModes makes of it.
func heldSets(f File) []configfs.NodeSet {
	was := f.Fields()
	now := heldModes(f, was)
	set := func(key string, value any) configfs.NodeSet {
		return configfs.NodeSet{Path: []string{"mcp", key}, Value: value}
	}
	sets := []configfs.NodeSet{set("read", now.McpReadMode), set("write", now.McpWriteMode), set("ddl", now.McpDdlMode)}
	if now.McpMaskedMode != was.McpMaskedMode {
		sets = append(sets, set("masked", now.McpMaskedMode))
	}
	return sets
}

// writeHeldLocked writes deny into each pending file that has no problem; a broken one waits.
func (l *Loader) writeHeldLocked() {
	stems, err := l.pendingHolds()
	if err != nil {
		slog.Warn("connections: read held rows", "scope", "config", "err", err)
		return
	}
	for _, stem := range stems {
		file := FileName(stem)
		e, ok := l.folder.Get(file)
		if !ok || e.Problem != nil || e.Value == nil {
			continue
		}
		sets := heldSets(*e.Value)
		if err := l.editLocked(file, func(src []byte) ([]byte, error) { return configfs.EditYAML(src, sets) }); err != nil {
			slog.Warn("connections: write held modes", "scope", "config", "file", file, "err", err)
		}
	}
}

func (l *Loader) pendingHolds() ([]string, error) {
	c := kiraschema.Connections
	sb := l.o.Dialect.Select(c.Stem).From(c.Table)
	sb.Where(sb.Equal(c.MCPQueriesHold, holdPending), sb.IsNotNull(c.Stem))
	rows, err := sqlb.Query(l.o.DB, sb)
	if err != nil {
		return nil, fmt.Errorf("connfiles: list held: %w", err)
	}
	defer rows.Close()
	var out []string
	for rows.Next() {
		var stem string
		if err := rows.Scan(&stem); err != nil {
			return nil, fmt.Errorf("connfiles: scan held: %w", err)
		}
		out = append(out, stem)
	}
	return out, rows.Err()
}

// DismissHold keeps connection id closed and ends its notice: a held connection gets MCP off in
// its file, a query hold that reached the file is cleared. A pending one is written to the file
// first, so a file that cannot be written is reported instead of the notice coming back.
func (l *Loader) DismissHold(id string) error {
	rec, ok := l.RecordOf(id)
	if !ok {
		return fmt.Errorf("%w: connection %s", ErrNotFound, id)
	}
	if rec.File.Fields().McpHeld {
		return l.Patch(id, configfs.NodeSet{Path: []string{"mcp", "enabled"}, Value: false})
	}
	c := kiraschema.Connections
	var hold int
	sb := l.o.Dialect.Select(c.MCPQueriesHold).From(c.Table)
	sb.Where(sb.Equal(c.ID, id))
	if err := sqlb.QueryRow(l.o.DB, sb).Scan(&hold); err != nil {
		return fmt.Errorf("connfiles: read hold: %w", err)
	}
	if hold == holdPending {
		if err := l.Patch(id, heldSets(rec.File)...); err != nil {
			return err
		}
	}
	ub := l.o.Dialect.Update(c.Table)
	ub.Set(ub.Assign(c.MCPQueriesHold, holdNone)).Where(ub.Equal(c.ID, id), ub.Equal(c.MCPQueriesHold, holdNotice))
	if _, err := sqlb.Exec(l.o.DB, ub); err != nil {
		return fmt.Errorf("connfiles: dismiss hold: %w", err)
	}
	return nil
}
