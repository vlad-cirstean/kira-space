package main

import (
	"encoding/json"
	"fmt"
	"path/filepath"
	"slices"

	"github.com/kirathecat/kira-studio/internal/fileservice"
)

// contractRow classifies one contract key; exactly one field is set.
type contractRow struct {
	Type    string `json:"type,omitempty"`
	Partial string `json:"partial,omitempty"`
	None    string `json:"none,omitempty"`
	// From is where a partial row's missing fields come from; only the Rust test reads it.
	From string `json:"from,omitempty"`
}

type contractTable struct {
	// MaxNone caps the rows with no wire type, MaxNoneValues the stored values they skip.
	MaxNone       int                    `json:"maxNone"`
	MaxNoneValues int                    `json:"maxNoneValues"`
	Keys          map[string]contractRow `json:"keys"`
}

// contractExprs are the type expressions the table names, the only part genwire reads.
func contractExprs(path string) ([]string, error) {
	abs, err := filepath.Abs(path)
	if err != nil {
		return nil, err
	}
	raw, err := fileservice.Host().ReadFile(abs)
	if err != nil {
		return nil, err
	}
	var table contractTable
	if err := json.Unmarshal(raw, &table); err != nil {
		return nil, fmt.Errorf("%s: %w", path, err)
	}
	var out []string
	for key, row := range table.Keys {
		set := 0
		for _, v := range []string{row.Type, row.Partial, row.None} {
			if v != "" {
				set++
			}
		}
		if set != 1 {
			return nil, fmt.Errorf("%s: row %q needs exactly one of type, partial, none", path, key)
		}
		if expr := row.Type + row.Partial; expr != "" {
			out = append(out, expr)
		}
	}
	slices.Sort(out)
	return slices.Compact(out), nil
}
