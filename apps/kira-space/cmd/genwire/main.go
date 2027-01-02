// Command genwire writes the Rust wire types of the GPUI app from the Go types behind the Go
// block's bound services, push channels, engine stream and doors, their schema hash for Go, and the
// flow tests' copy of those types with typed services.
//
//	go run -tags server ./apps/kira-space/cmd/genwire [-check]
package main

import (
	"errors"
	"flag"
	"fmt"
	"io/fs"
	"maps"
	"os"
	"path/filepath"
	"regexp"
	"slices"
	"strings"

	goblock "github.com/kirathecat/kira-studio/apps/kira-space/internal/block"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	doorin "github.com/kirathecat/kira-studio/apps/kira-space/internal/door/in"
	doorout "github.com/kirathecat/kira-studio/apps/kira-space/internal/door/out"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/testseam"
	"github.com/kirathecat/kira-studio/internal/fileservice"
)

const (
	workspaceDir = "apps/kira-space-gpui"
	generatedDir = workspaceDir + "/crates/kira-wire/src/generated"
	registryFile = workspaceDir + "/crates/kira-wire/tests/registry/generated.rs"
	hashFile     = "internal/wireschema/schema_gen.go"
	contractFile = "apps/kira-space/cmd/genwire/testdata/contract-types.json"

	spacePkg = repoModule + "apps/kira-space/internal/"
)

var schemaFiles = []string{"packages/shared/protocol/wire.fbs", "packages/git-ipc/schema/gitwire.fbs"}

// moduleAlias names a package whose last path element another package also has.
var moduleAlias = map[string]string{}

// streamTypes are the JSON structs of the engine stream. Engine responses travel as
// FlatBuffers. A struct the UI reads must say "toUi": only those are marked sent.
var streamTypes = []streamType{
	{spacePkg + "adapterhost.requestFrame", "toGo"},
	{spacePkg + "adapterhost.ReadRequestWire", "toGo"},
	{spacePkg + "adapterhost.CountRequestWire", "toGo"},
	{spacePkg + "adapterhost.InvalidateRequestWire", "toGo"},
	{spacePkg + "adapterhost.PreviewRequestWire", "toGo"},
	{spacePkg + "adapterhost.MutateRequestWire", "toGo"},
	{spacePkg + "adapterhost.ExecuteRequestWire", "toGo"},
	{spacePkg + "adapterhost.ObjectDownloadRequestWire", "toGo"},
}

var loadPatterns = []string{
	"./apps/kira-space/internal/block",
	"./apps/kira-space/internal/door",
	"./apps/kira-space/internal/door/in",
	"./apps/kira-space/internal/door/out",
	"./apps/kira-space/internal/adapterhost",
	"./apps/kira-space/internal/testseam",
	"./apps/kira-space/cmd/genwire",
	"./internal/mcpcall",
}

// plainTypes are the contract types of deleted services, which kira-wire keeps by hand: a whole
// module when the list is nil.
var plainTypes = map[string][]string{
	"adewire": nil, "agentcfg": nil, "agentmcp": nil, "agentport": nil, "approvals": nil, "codeworkspace": nil,
	"configsync": nil, "docker": nil, "filesearch": nil, "githost": nil, "gitrpc": nil, "gitsession": nil,
	"llmprompts": nil, "mobileweb": nil, "openedfiles": nil, "oplog": nil, "porcelain": nil, "prompts": nil,
	"repocfg": nil, "scriptruns": nil, "scripts": nil, "terminal": nil,
	"bridge": {"AdeTaskFileDir", "AdeTaskFileStatus", "AdeTaskLaunchers", "AppInfo", "TabCaps", "TabsMoveArgs", "TabsMoveResult"},
}

var exprName = regexp.MustCompile(`(\w+)\.(\w+)`)

// knownExprs drops the expressions that name a plain type.
func knownExprs(exprs []string) []string {
	return slices.DeleteFunc(exprs, func(expr string) bool {
		return slices.ContainsFunc(exprName.FindAllStringSubmatch(expr, -1), func(m []string) bool {
			names, plain := plainTypes[m[1]]
			return plain && (names == nil || slices.Contains(names, m[2]))
		})
	})
}

func appInput(root string) (input, error) {
	exprs, err := contractExprs(filepath.Join(root, contractFile))
	if err != nil {
		return input{}, err
	}
	return input{
		// The methods are named by type, so a zero block serves.
		services:    (&goblock.Block{}).Services(),
		channels:    bridge.BlockChannels,
		doorOut:     doorout.Rows(),
		doorIn:      doorin.Rows(),
		streams:     streamTypes,
		testCalls:   testseam.Calls,
		testAsks:    testseam.HostCalls,
		exprs:       knownExprs(exprs),
		patterns:    loadPatterns,
		alias:       moduleAlias,
		shapes:      shapes,
		handWritten: handWritten,
		dir:         root,
	}, nil
}

// files renders every generated file, formatted, keyed by its path below root.
func files(root string, out *output, hash string) (map[string]string, error) {
	workspace := filepath.Join(root, workspaceDir)
	rendered := map[string]string{}
	add := func(path, source string) error {
		formatted, err := rustfmt(workspace, source)
		if err != nil {
			return fmt.Errorf("%s: %w", path, err)
		}
		rendered[path] = formatted
		return nil
	}
	for name, source := range out.modules {
		if err := add(generatedDir+"/"+name+".rs", source); err != nil {
			return nil, err
		}
	}
	if err := add(registryFile, out.registry); err != nil {
		return nil, err
	}
	// rustfmt on its own would follow the module list, so mod.rs is written as it must read.
	rendered[generatedDir+"/mod.rs"] = modFile(slices.Sorted(maps.Keys(out.modules)), hash)
	goSources, err := out.goFiles(hash)
	if err != nil {
		return nil, err
	}
	maps.Copy(rendered, goSources)
	rendered[hashFile] = "// Code generated by genwire. DO NOT EDIT.\n\n" +
		"// Package wireschema holds the hash of the wire types both processes were built from.\n" +
		"package wireschema\n\n// Hash is kira-wire's SCHEMA_HASH.\n" +
		fmt.Sprintf("const Hash = %q\n", hash)
	return rendered, nil
}

// stale lists generated modules on disk that no longer exist.
func stale(root string, want map[string]string) ([]string, error) {
	entries, err := fileservice.Host().ReadDir(filepath.Join(root, generatedDir))
	if err != nil {
		return nil, err
	}
	var out []string
	for _, e := range entries {
		name := generatedDir + "/" + e.Name
		if _, ok := want[name]; ok || strings.HasSuffix(e.Name, "_generated.rs") {
			continue
		}
		out = append(out, name)
	}
	copies, err := fileservice.Host().ReadDir(filepath.Join(root, goDir))
	if errors.Is(err, fs.ErrNotExist) {
		return out, nil
	}
	if err != nil {
		return nil, err
	}
	for _, dir := range copies {
		for _, file := range []string{goTypesFile, "api_gen.go", "recorded_gen_test.go"} {
			name := goDir + "/" + dir.Name + "/" + file
			if _, ok := want[name]; ok {
				continue
			}
			if _, err := fileservice.Host().Stat(filepath.Join(root, name)); err == nil {
				out = append(out, name)
			}
		}
	}
	return out, nil
}

func repoRoot() (string, error) {
	dir, err := os.Getwd()
	if err != nil {
		return "", err
	}
	for {
		if _, err := fileservice.Host().Stat(filepath.Join(dir, "go.mod")); err == nil {
			return dir, nil
		}
		up := filepath.Dir(dir)
		if up == dir {
			return "", fmt.Errorf("no go.mod above the working directory")
		}
		dir = up
	}
}

func run(check bool) error {
	root, err := repoRoot()
	if err != nil {
		return err
	}
	in, err := appInput(root)
	if err != nil {
		return err
	}
	out, err := generate(in)
	if err != nil {
		return err
	}
	var schemas [][]byte
	for _, f := range schemaFiles {
		b, err := fileservice.Host().ReadFile(filepath.Join(root, f))
		if err != nil {
			return err
		}
		schemas = append(schemas, b)
	}
	want, err := files(root, out, schemaHash(out, schemas...))
	if err != nil {
		return err
	}
	old, err := stale(root, want)
	if err != nil {
		return err
	}
	var differ []string
	for _, path := range slices.Sorted(maps.Keys(want)) {
		full := filepath.Join(root, path)
		have, err := fileservice.Host().ReadFile(full)
		if err == nil && string(have) == want[path] {
			continue
		}
		differ = append(differ, path)
		if check {
			continue
		}
		if err := fileservice.Host().MkdirAll(filepath.Dir(full)); err != nil {
			return err
		}
		if err := fileservice.Host().WriteFile(full, []byte(want[path]), 0o644); err != nil {
			return err
		}
	}
	if check {
		if differ = append(differ, old...); len(differ) > 0 {
			return fmt.Errorf("generated wire code is out of date, run `bun run generate:rust`:\n  %s", strings.Join(differ, "\n  "))
		}
		return nil
	}
	for _, path := range old {
		if err := fileservice.Host().Remove(filepath.Join(root, path)); err != nil {
			return err
		}
	}
	fmt.Printf("genwire: %d files written, %d removed\n", len(differ), len(old))
	return nil
}

func main() {
	check := flag.Bool("check", false, "fail if a generated file is out of date; write nothing")
	flag.Parse()
	if err := run(*check); err != nil {
		fmt.Fprintln(os.Stderr, "genwire:", err)
		os.Exit(1)
	}
}
