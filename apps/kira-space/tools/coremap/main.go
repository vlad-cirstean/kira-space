// Command coremap prints the numbers the Rust backend chapter plans with: lines per area, what
// crosses each cut, app methods and tables, unit tests and flow tests. Usage: bun run core:map
// [-json file]. `coremap ledger` (bun run tests:ledger) checks the test ledger.
package main

import (
	"encoding/json"
	"flag"
	"fmt"
	"io"
	"os"
	"slices"
	"sort"
	"strconv"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/tools/coremap/areas"
)

type report struct {
	Lines        map[string]int                 `json:"linesByArea"`
	TotalLines   int                            `json:"totalLines"`
	BlockLines   int                            `json:"blockLines"`
	Replaced     int                            `json:"replacedLines"`
	Matrix       map[string]string              `json:"callsAndTypesByPair"`
	Block        cut                            `json:"blockBoundary"`
	BlockPkgs    int                            `json:"blockPackages"`
	Cuts         map[string]cut                 `json:"areaCuts"`
	Helpers      []helper                       `json:"blockHelpers"`
	Allowed      int                            `json:"allowedHelperLines"`
	External     map[string]map[string][]string `json:"blockOutsideAccess"`
	Services     []service                      `json:"services"`
	Methods      int                            `json:"appMethods"`
	BlockMethods int                            `json:"blockAppMethods"`
	Tables       map[string]map[string][]string `json:"tables"`
	SameFolder   map[string][]string            `json:"blockSameFolderUses"`
	UnitTests    map[string]int                 `json:"unitTestsByArea"`
	Flows        *flowReport                    `json:"flows"`
}

// cutAreas are the areas whose cut the chapter's figures name.
var cutAreas = []string{"ade", "git", "harness", "phone"}

func main() {
	if len(os.Args) > 1 && os.Args[1] == "ledger" {
		if err := ledger(os.Stdout, os.Args[2:]); err != nil {
			fmt.Fprintln(os.Stderr, "coremap ledger:", err)
			os.Exit(1)
		}
		return
	}
	out := flag.String("json", "", "also write the report as JSON to this file")
	flag.Parse()
	if err := run(os.Stdout, *out); err != nil {
		fmt.Fprintln(os.Stderr, "coremap:", err)
		os.Exit(1)
	}
}

func run(w io.Writer, jsonFile string) error {
	r, err := measure()
	if err != nil {
		return err
	}
	r.print(w)
	if jsonFile == "" {
		return nil
	}
	b, err := json.MarshalIndent(r, "", "  ")
	if err != nil {
		return err
	}
	return os.WriteFile(jsonFile, append(b, '\n'), 0o644)
}

func measure() (*report, error) {
	root, err := moduleRoot()
	if err != nil {
		return nil, err
	}
	areaOf := areas.New()
	pkgs, err := listPackages(root)
	if err != nil {
		return nil, err
	}
	r := &report{Cuts: map[string]cut{}}
	if r.Lines, err = lineCounts(root, areaOf, pkgs); err != nil {
		return nil, err
	}
	for area, n := range r.Lines {
		r.TotalLines += n
		if slices.Contains(areas.BlockAreas, area) {
			r.BlockLines += n
		}
	}
	r.Replaced = r.TotalLines - r.BlockLines - r.Lines[areas.Testing] - r.Lines[areas.Util]
	for _, p := range pkgs {
		if slices.Contains(areas.BlockAreas, areaOf.Pkg(p.ImportPath)) {
			r.BlockPkgs++
		}
	}
	if r.UnitTests, err = unitTests(root, areaOf, pkgs); err != nil {
		return nil, err
	}
	if r.Helpers, err = blockHelpers(areaOf, pkgs); err != nil {
		return nil, err
	}
	if r.Allowed, err = allowedLines(pkgs); err != nil {
		return nil, err
	}
	return r, r.measureGraph(root, areaOf)
}

func (r *report) measureGraph(root string, areaOf *areas.Map) error {
	g, err := loadGraph(root)
	if err != nil {
		return err
	}
	l := linksOf(areaOf, g)
	r.Matrix = l.matrix()
	r.Block = l.crossing(areas.BlockAreas)
	for _, a := range cutAreas {
		r.Cuts[a] = l.crossing([]string{a})
	}
	r.External = g.externalUses(areaOf)
	r.SameFolder = g.sameFolder(areaOf)
	if r.Services, err = boundServices(areaOf, g); err != nil {
		return err
	}
	for _, s := range r.Services {
		r.Methods += len(s.Methods)
		if slices.Contains(areas.BlockAreas, s.Area) {
			r.BlockMethods += len(s.Methods)
		}
	}
	if r.Tables, err = tableUses(root, areaOf, g); err != nil {
		return err
	}
	r.Flows, err = flows(root, r.Services)
	return err
}

func itoa(n int) string { return strconv.Itoa(n) }

// ranked lists a count map, largest first.
func ranked(m map[string]int) []string {
	keys := sortedKeys(m)
	sort.SliceStable(keys, func(i, j int) bool { return m[keys[i]] > m[keys[j]] })
	for i, k := range keys {
		keys[i] = k + " " + itoa(m[k])
	}
	return keys
}

func sortedKeys[V any](m map[string]V) []string {
	keys := make([]string, 0, len(m))
	for k := range m {
		keys = append(keys, k)
	}
	sort.Strings(keys)
	return keys
}

func (r *report) print(w io.Writer) {
	p := func(format string, args ...any) { fmt.Fprintf(w, format+"\n", args...) }
	p("== Go lines without tests")
	p("total %d, block %d, replaced %d (total less block, testing and util)", r.TotalLines, r.BlockLines, r.Replaced)
	p("%s", strings.Join(ranked(r.Lines), "\n"))
	p("\n== Cuts (functions, types)")
	p("block out %d, in %d, types %d, packages %d", r.Block.Out.Functions, r.Block.In.Functions, r.Block.Out.Types+r.Block.In.Types, r.BlockPkgs)
	for _, a := range cutAreas {
		c := r.Cuts[a]
		p("%s out %d in %d, both %d, lines %d", a, c.Out.Functions, c.In.Functions, c.Out.Functions+c.In.Functions, r.Lines[a])
	}
	for _, d := range []struct {
		name string
		dir  direction
	}{{"out of the block", r.Block.Out}, {"into the block", r.Block.In}} {
		p("\n-- %s", d.name)
		for _, k := range sortedKeys(d.dir.ByPair) {
			p("%s %d: %s", k, len(d.dir.ByPair[k]), strings.Join(d.dir.ByPair[k], " "))
		}
	}
	p("\n== Calls/types between areas")
	for _, k := range sortedKeys(r.Matrix) {
		p("%s %s", k, r.Matrix[k])
	}
	p("\n== App methods: %d in %d services, block %d", r.Methods, len(r.Services), r.BlockMethods)
	r.printServices(p)
	p("\n== Tables: %d", len(r.Tables))
	for _, t := range sortedKeys(r.Tables) {
		p("%s: %s", t, strings.Join(sortedKeys(r.Tables[t]), " "))
	}
	r.printHelpersAndOutside(p)
	p("\n== Block files using core declarations of their folder: %d", len(r.SameFolder))
	for _, file := range sortedKeys(r.SameFolder) {
		p("%s: %s", file, strings.Join(r.SameFolder[file], ", "))
	}
	p("\n== Unit tests per area: %s", strings.Join(ranked(r.UnitTests), ", "))
	moved := 0
	for a, n := range r.UnitTests {
		if a != areas.Testing && a != areas.Util && !slices.Contains(areas.BlockAreas, a) {
			moved += n
		}
	}
	p("unit tests of moving code %d", moved)
	r.printFlows(p)
}

func (r *report) printServices(p func(string, ...any)) {
	byArea := map[string][]string{}
	count := map[string]int{}
	for _, s := range r.Services {
		byArea[s.Area] = append(byArea[s.Area], s.Type+":"+itoa(len(s.Methods)))
		count[s.Area] += len(s.Methods)
	}
	for _, line := range ranked(count) {
		area, _, _ := strings.Cut(line, " ")
		p("%s (%s)", line, strings.Join(byArea[area], " "))
	}
}

func (r *report) printHelpersAndOutside(p func(string, ...any)) {
	total := 0
	for _, h := range r.Helpers {
		total += h.Lines
	}
	p("\n== Helpers the block may import: %d, %d lines", len(areas.Helpers), r.Allowed)
	p("\n== Packages outside the block it imports: %d, %d lines", len(r.Helpers), total)
	for _, h := range r.Helpers {
		p("%s %s %d", h.Package, h.Area, h.Lines)
	}
	p("\n== Block's use of os, exec and network")
	for _, a := range sortedKeys(r.External) {
		for _, k := range sortedKeys(r.External[a]) {
			p("%s %s %d", a, k, len(r.External[a][k]))
		}
	}
}

func (r *report) printFlows(p func(string, ...any)) {
	f := r.Flows
	p("\n== Flow tests: %d in %d packages, block %d, rest %d", f.Tests, f.Packages, f.BlockTests, f.Tests-f.BlockTests)
	p("by phase: %s", strings.Join(ranked(f.Phases), ", "))
	p("App.W uses %d, inside %d; tests with a direct inside use %d; files with one %d of %d", f.Uses, f.Inside, f.InsideTests, f.InsideFiles, f.Files)
	p("option uses %d of %d: %s", f.OptionUses, len(f.Options), strings.Join(ranked(f.Options), ", "))
	for _, name := range sortedKeys(f.ByPackage) {
		pk := f.ByPackage[name]
		p("\n%s: %d tests, %d uses, %d inside", name, pk.Tests, pk.Uses, pk.Inside)
		if len(pk.ByInside) > 0 {
			p("  inside: %s", strings.Join(ranked(pk.ByInside), ", "))
		}
		if len(pk.Options) > 0 {
			p("  options: %s", strings.Join(ranked(pk.Options), ", "))
		}
	}
}
