package internal_test

import (
	"path"
	"slices"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/tools/coremap/areas"
	"github.com/kirathecat/kira-studio/internal/layeringtest"
)

const repoRoot = "../../.."

func blockRules(t *testing.T) layeringtest.BlockRules {
	t.Helper()
	tables, err := layeringtest.SchemaTables(repoRoot + "/internal/kiraschema/kiraschema_gen.go")
	if err != nil {
		t.Fatal(err)
	}
	of := areas.New()
	helper := func(dir string) bool { return areas.Helpers[dir] != "" }
	return layeringtest.BlockRules{
		Root:   repoRoot,
		Module: areas.ModulePath,
		Dirs:   []string{"apps/kira-space/internal", "apps/kira-space/cmd", "internal", "packages/theme/src/i18n"},
		Trim:   areas.AppPrefix,
		// The table names themselves, and test support.
		Ignore: func(file string) bool {
			return of.File(file) == areas.Testing || file == "internal/kiraschema/kiraschema_gen.go"
		},
		InBlock: func(file string) bool { return areas.IsBlock(of.File(file)) },
		Allowed: func(dir string) bool {
			if areas.Mixed(dir) {
				return true
			}
			return areas.IsBlock(of.Pkg(dir)) || helper(dir) || slices.Contains(areas.Doors, dir)
		},
		Helper: helper,
		Mixed:  areas.Mixed,
		Shared: func(file string) bool { return areas.Shared[file] != "" },
		Typed:  true,
		BlockDir: func(dir string) bool {
			return !areas.Mixed(dir) && areas.IsBlock(of.Pkg(dir))
		},
		Composes: func(file, dir string) bool {
			may, ok := areas.Composition[path.Dir(file)]
			return ok && (may == nil || slices.Contains(may, dir))
		},
		Tables:      tables,
		BlockTables: areas.BlockTables,
		SplitTables: areas.SplitTables,
		RustDir:     "apps/kira-space-gpui/crates",
		RustExempt: []layeringtest.Exempt{{
			File: "apps/kira-space-gpui/crates/kira-svc-store/src/sealed.rs",
			Why:  "holds_sealed asks whether kira.db holds a sealed value; P1023 narrows it to what stays there",
			Statements: []string{
				"SELECT EXISTS(SELECT 1 FROM secret_values WHERE value != '')",
				"SELECT EXISTS(SELECT 1 FROM connections WHERE mask_correlation_key != '')",
				"SELECT EXISTS(SELECT 1 FROM api_variable_history WHERE secret_value != '')",
				"SELECT EXISTS(SELECT 1 FROM environment_variable_history WHERE secret_value != '')",
			},
		}},
	}
}

// The Go block (database tools and the API client) reaches the rest only through its two doors, and
// each side names only its own tables.
func TestBlockKeepsToItsDoors(t *testing.T) {
	layeringtest.Block(t, blockRules(t))
}

func TestDoorsImportNothingElse(t *testing.T) {
	const door = "apps/kira-space/internal/door"
	for pkg, allowed := range map[string][]string{
		door: nil, door + "/in": {door}, door + "/out": {door, "internal/appevent"},
	} {
		layeringtest.RunOnly(t, areas.ModulePath, pkg, allowed)
	}
}
