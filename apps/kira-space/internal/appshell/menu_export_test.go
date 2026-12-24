package appshell

import (
	"bytes"
	"encoding/json"
	"flag"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/internal/shell"
	"github.com/wailsapp/wails/v3/pkg/application"
)

var update = flag.Bool("update", false, "rewrite the GPUI menu order data")

// The GPUI menu test reads this file, so a template change on either side fails.
const menuData = "../../../kira-space-gpui/crates/kira-app/testdata/menu.json"

type menuEntry struct {
	Separator bool   `json:"separator,omitempty"`
	Role      string `json:"role,omitempty"`
	Label     string `json:"label,omitempty"`
	Channel   string `json:"channel,omitempty"`
	Action    string `json:"action,omitempty"`
}

type menuSection struct {
	Label string      `json:"label"`
	Items []menuEntry `json:"items"`
}

var roleNames = map[application.Role]string{
	application.About: "about", application.Undo: "undo", application.Redo: "redo", application.Cut: "cut",
	application.Copy: "copy", application.Paste: "paste", application.SelectAll: "selectAll",
	application.ServicesMenu: "services", application.Hide: "hide", application.HideOthers: "hideOthers",
	application.ShowAll: "showAll", application.Minimise: "minimise", application.Zoom: "zoom",
	application.CloseWindow: "closeWindow",
}

// labelKeys maps each backend menu message of the English catalog to its key.
func labelKeys(t *testing.T, appName string) map[string]string {
	t.Helper()
	raw, err := os.ReadFile("../../../../packages/theme/src/i18n/en.json")
	if err != nil {
		t.Fatal(err)
	}
	var tree map[string]any
	if err := json.Unmarshal(raw, &tree); err != nil {
		t.Fatal(err)
	}
	out := map[string]string{}
	var walk func(path string, node any)
	walk = func(path string, node any) {
		switch v := node.(type) {
		case map[string]any:
			for k, child := range v {
				walk(path+"."+k, child)
			}
		case string:
			if !strings.Contains(path, ".menu.") {
				return
			}
			msg := strings.ReplaceAll(v, "{appName}", appName)
			if other, taken := out[msg]; taken {
				t.Fatalf("%q is both %s and %s", msg, other, path)
			}
			out[msg] = path
		}
	}
	walk("backend", tree["backend"])
	return out
}

func TestMenuExport(t *testing.T) {
	const appName = "Kira Space"
	keys := labelKeys(t, appName)
	key := func(label string) string {
		if label == appName {
			return ""
		}
		k, ok := keys[label]
		if !ok {
			t.Fatalf("no menu key for %q", label)
		}
		return k
	}
	var sections []menuSection
	for _, s := range BuildTemplate(appName, false) {
		out := menuSection{Label: key(s.Label)}
		for _, item := range s.Items {
			var e menuEntry
			switch item.Kind {
			case shell.ItemSeparator:
				e.Separator = true
			case shell.ItemRole:
				if e.Role = roleNames[item.Role]; e.Role == "" {
					t.Fatalf("unnamed menu role %d", item.Role)
				}
			default:
				e = menuEntry{Label: key(item.Label), Channel: item.Channel, Action: item.Action}
				switch item.Kind {
				case shell.ItemQuit:
					e.Action = "quit"
				case shell.ItemNewWindow:
					e.Action = "window.new"
				}
			}
			out.Items = append(out.Items, e)
		}
		sections = append(sections, out)
	}
	var buf bytes.Buffer
	enc := json.NewEncoder(&buf)
	enc.SetIndent("", "  ")
	if err := enc.Encode(sections); err != nil {
		t.Fatal(err)
	}
	if *update {
		if err := os.MkdirAll(filepath.Dir(menuData), 0o755); err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(menuData, buf.Bytes(), 0o644); err != nil {
			t.Fatal(err)
		}
		return
	}
	got, err := os.ReadFile(menuData)
	if err != nil || !bytes.Equal(got, buf.Bytes()) {
		t.Fatalf("%s is stale (%v): run go test ./apps/kira-space/internal/appshell -update", menuData, err)
	}
}
