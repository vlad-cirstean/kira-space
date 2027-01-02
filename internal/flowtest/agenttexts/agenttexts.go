// Package agenttexts reads the agent texts a test compares with, from the data file the Rust
// registry keeps current (kira-agent-texts/testdata/registry.json).
package agenttexts

import (
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
	"runtime"
	"strings"
	"sync"
	"text/template"
)

// Entry is one text. Apps are "space" and "studio".
type Entry struct {
	ID      string   `json:"id"`
	Apps    []string `json:"apps"`
	Default string   `json:"default"`
}

var load = sync.OnceValues(func() ([]Entry, error) {
	_, self, _, ok := runtime.Caller(0)
	if !ok {
		return nil, fmt.Errorf("agenttexts: no source path")
	}
	root := filepath.Join(filepath.Dir(self), "..", "..", "..")
	raw, err := os.ReadFile(filepath.Join(root, "apps/kira-space-gpui/crates/kira-agent-texts/testdata/registry.json"))
	if err != nil {
		return nil, err
	}
	var out []Entry
	return out, json.Unmarshal(raw, &out)
})

// All is every entry.
func All() []Entry {
	entries, err := load()
	if err != nil {
		panic(err)
	}
	return entries
}

// Render is the default text of id for vars, whose fields or keys are the template's names. It
// panics on an unknown id or a variable the text cannot read.
func Render(id string, vars any) string {
	set := template.New("").Option("missingkey=error").Funcs(template.FuncMap{
		"inc":  func(i int) int { return i + 1 },
		"join": strings.Join,
	})
	var text string
	found := false
	for _, e := range All() {
		if e.ID == id {
			text, found = e.Default, true
		}
		// Only for {{template}}: a literal default may not parse.
		_, _ = set.New(e.ID).Parse(e.Default)
	}
	if !found {
		panic("agenttexts: unknown text " + id)
	}
	// Without a variable or an action of its own, the text stands as written.
	if !strings.Contains(text, "{{") {
		return text
	}
	var b strings.Builder
	if err := set.ExecuteTemplate(&b, id, vars); err != nil {
		panic(fmt.Sprintf("agenttexts: %s: %v", id, err))
	}
	return b.String()
}
