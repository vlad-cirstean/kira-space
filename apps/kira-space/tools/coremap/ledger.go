package main

import (
	"errors"
	"flag"
	"fmt"
	"io"
	"io/fs"
	"maps"
	"os"
	"path"
	"path/filepath"
	"regexp"
	"slices"
	"sort"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/tools/coremap/areas"
	"github.com/kirathecat/kira-studio/apps/kira-space/tools/internal/gotests"
	"github.com/kirathecat/kira-studio/internal/flowtest"
)

// The test ledger decides, for every Go unit test of code that moves to Rust, what becomes of it.
// One file per area, ledger/<area>.txt, sorted rows:
//
//	<package>.<Test>: <phase> port
//	<package>.<Test>: <phase> ported <crate> <test>
//	<package>.<Test>: <phase> covered <flow package>.<Test>
//	<package>.<Test>: <phase> drop <reason>
//	<package>.<Test>: <phase> keep <reason>
//	<folder>/testdata: <phase>
//
// `keep` is for a package that stays: a helper, a door or the wire generator.
// A package is its folder relative to the module.
const ledgerDir = "apps/kira-space/tools/coremap/ledger"

// portPhases are the chapter's rows that move code; review rows take no test.
var portPhases = strings.Fields("P1017 P1018 P1019 P1020 P1022 P1023 P1024 P1025 P1026 P1027 P1028 " +
	"P1030 P1031 P1032 P1033 P1034 P1035 P1037 P1038 P1039 P1040 P1041 P1042 " +
	"P1044 P1045 P1046 P1047 P1048 P1049 P1051 P1052 P1053 P1054 P1055")

type ledgerRow struct {
	name, phase, word, args, file string
}

// ledgerTree is what a row is checked against.
type ledgerTree struct {
	tests    map[string]string // moving test, "<package>.<Test>", to its area
	testdata map[string]string // moving testdata folder to its area
	flows    map[string]bool   // flow test, "<package below flows>.<Test>"
	// hasGo reports whether the folder still holds code a row of area could be about: any Go
	// file, or in a mixed folder, which keeps the block's files, one of that area.
	hasGo    func(folder, area string) bool
	stays    func(pkg string) bool
	rustTest func(crate, test string) (bool, error)
}

func isTestdata(name string) bool { return path.Base(name) == "testdata" }

func splitTest(name string) (pkg, test string) {
	i := strings.LastIndex(name, ".Test")
	if i < 0 {
		return "", name
	}
	return name[:i], name[i+1:]
}

// parseLedger reads one area file. ReadExempt keeps the last of two equal names and no order, so
// duplicates and order are checked on the lines themselves.
func parseLedger(file string) ([]ledgerRow, []string, error) {
	values, err := flowtest.ReadExempt(file)
	if err != nil {
		return nil, nil, err
	}
	b, err := os.ReadFile(file)
	if err != nil {
		return nil, nil, err
	}
	base := filepath.Base(file)
	var rows []ledgerRow
	var problems []string
	var last [2]string // per section: tests, testdata
	for n, line := range strings.Split(string(b), "\n") {
		line = strings.TrimSpace(line)
		if line == "" || strings.HasPrefix(line, "#") {
			continue
		}
		name, _, _ := strings.Cut(line, ": ")
		name = strings.TrimSpace(name)
		section := 0
		if isTestdata(name) {
			section = 1
		}
		switch {
		case name == last[section]:
			problems = append(problems, fmt.Sprintf("%s:%d: %s has two rows", base, n+1, name))
			continue
		case name < last[section]:
			problems = append(problems, fmt.Sprintf("%s:%d: %s is out of order", base, n+1, name))
		}
		last[section] = name
		f := strings.Fields(values[name])
		r := ledgerRow{name: name, phase: f[0], file: base}
		if len(f) > 1 {
			r.word, r.args = f[1], strings.Join(f[2:], " ")
		}
		rows = append(rows, r)
	}
	return rows, problems, nil
}

func checkLedger(rows []ledgerRow, t ledgerTree) ([]string, error) {
	var problems []string
	bad := func(r ledgerRow, format string, args ...any) {
		problems = append(problems, r.file+": "+r.name+": "+fmt.Sprintf(format, args...))
	}
	seen := map[string]bool{}
	for _, r := range rows {
		if seen[r.name] {
			bad(r, "has two rows")
			continue
		}
		seen[r.name] = true
		if !slices.Contains(portPhases, r.phase) {
			bad(r, "unknown phase %q", r.phase)
		}
		if isTestdata(r.name) {
			area, ok := t.testdata[r.name]
			switch {
			case r.word != "":
				bad(r, "a testdata row holds only its phase")
			case ok && r.file != area+".txt":
				bad(r, "belongs in %s.txt", area)
			case !ok && t.hasGo(path.Dir(r.name), strings.TrimSuffix(r.file, ".txt")):
				bad(r, "no such testdata folder")
			}
			continue
		}
		if err := checkWord(r, t, bad); err != nil {
			return nil, err
		}
		area, ok := t.tests[r.name]
		if ok {
			if r.file != area+".txt" {
				bad(r, "belongs in %s.txt", area)
			}
			continue
		}
		pkg, _ := splitTest(r.name)
		// An open row outlives the deleted Go package: the reference keeps the test.
		if r.word == "keep" || r.word == "port" && t.hasGo(pkg, strings.TrimSuffix(r.file, ".txt")) {
			bad(r, "no such test")
		}
	}
	for name, area := range t.tests {
		if !seen[name] {
			problems = append(problems, area+".txt: "+name+": test has no row")
		}
	}
	for name, area := range t.testdata {
		if !seen[name] {
			problems = append(problems, area+".txt: "+name+": testdata folder has no row")
		}
	}
	sort.Strings(problems)
	return problems, nil
}

func checkWord(r ledgerRow, t ledgerTree, bad func(ledgerRow, string, ...any)) error {
	switch r.word {
	case "port":
		if r.args != "" {
			bad(r, "port takes nothing after it")
		}
	case "drop", "keep":
		if r.args == "" {
			bad(r, "%s needs a reason", r.word)
		}
		if pkg, _ := splitTest(r.name); r.word == "keep" && !t.stays(pkg) {
			bad(r, "%s is not a package that stays", pkg)
		}
	case "covered":
		if !t.flows[r.args] {
			bad(r, "no flow test %q", r.args)
		}
	case "ported":
		crate, test, ok := strings.Cut(r.args, " ")
		if !ok {
			bad(r, "want `ported <crate> <test>`")
			return nil
		}
		found, err := t.rustTest(crate, test)
		if err != nil {
			return err
		}
		if !found {
			bad(r, "no Rust test %s in crate %s", test, crate)
		}
	default:
		bad(r, "unknown word %q", r.word)
	}
	return nil
}

// skipDirs hold no source of the module's own.
var skipDirs = []string{".git", "node_modules", "target", "vendor"}

func walkDirs(root string, visit func(p string, d fs.DirEntry) error) error {
	return filepath.WalkDir(root, func(p string, d fs.DirEntry, err error) error {
		if err != nil {
			return err
		}
		if d.IsDir() && slices.Contains(skipDirs, d.Name()) {
			return fs.SkipDir
		}
		return visit(p, d)
	})
}

func moves(area string) bool {
	return area != areas.Testing && !slices.Contains(areas.BlockAreas, area)
}

// movingTestdata finds the testdata folders of packages whose code moves.
func movingTestdata(root string, areaOf *areas.Map) (map[string]string, error) {
	out := map[string]string{}
	err := walkDirs(root, func(p string, d fs.DirEntry) error {
		if !d.IsDir() || d.Name() != "testdata" {
			return nil
		}
		rel := relTo(root, p)
		if area := areaOf.Pkg(path.Dir(rel)); area != "" && moves(area) {
			out[rel] = area
		}
		return fs.SkipDir
	})
	return out, err
}

func flowTestNames(root string) (map[string]bool, error) {
	files, err := flowFiles(root)
	if err != nil {
		return nil, err
	}
	out := map[string]bool{}
	for _, file := range files {
		names, err := gotests.Names(file)
		if err != nil {
			return nil, err
		}
		pkg := strings.TrimPrefix(relTo(root, filepath.Dir(file)), flowsDir+"/")
		for _, n := range names {
			out[pkg+"."+n] = true
		}
	}
	return out, nil
}

var crateName = regexp.MustCompile(`(?m)^\[package\][^\[]*?^name\s*=\s*"([^"]+)"`)

var (
	rustComment = regexp.MustCompile(`(?m)^[ \t]*//.*$`)
	testAttr    = regexp.MustCompile(`#\[[ \t]*(?:\w+::)*(?:test|rstest|test_case)[ \t]*[\](]`)
	ignoreAttr  = regexp.MustCompile(`#\[[ \t]*(?:ignore\b|cfg_attr\([^\n]*\bignore\b)`)
)

// runs reports whether the attributes above a function make it a test that cargo runs.
func runs(attributes string) bool {
	attributes = rustComment.ReplaceAllString(attributes, "")
	return testAttr.MatchString(attributes) && !ignoreAttr.MatchString(attributes)
}

// rustTestFinder looks for a test function by name in the sources of one crate.
func rustTestFinder(root string) func(crate, test string) (bool, error) {
	var crates map[string]string
	return func(crate, test string) (bool, error) {
		if crates == nil {
			crates = map[string]string{}
			err := walkDirs(root, func(p string, d fs.DirEntry) error {
				if d.Name() != "Cargo.toml" {
					return nil
				}
				b, err := os.ReadFile(p)
				if m := crateName.FindSubmatch(b); m != nil {
					crates[string(m[1])] = filepath.Dir(p)
				}
				return err
			})
			if err != nil {
				return false, err
			}
		}
		dir, ok := crates[crate]
		if !ok {
			return false, nil
		}
		// The function with the attributes and comments above it.
		re, err := regexp.Compile(`(?m)^((?:[ \t]*(?:(?:#\[|//)[^\n]*)?\n)*)[ \t]*((?:#\[[^\]]*\][ \t]*)*)` +
			`(?:pub(?:\([^)]*\))?[ \t]+)?(?:async[ \t]+)?fn[ \t]+` + regexp.QuoteMeta(test) + `\b`)
		if err != nil {
			return false, err
		}
		found := false
		err = walkDirs(dir, func(p string, d fs.DirEntry) error {
			if d.IsDir() || !strings.HasSuffix(p, ".rs") {
				return nil
			}
			b, err := os.ReadFile(p)
			if slices.ContainsFunc(re.FindAllSubmatch(b, -1), func(m [][]byte) bool { return runs(string(m[1]) + string(m[2])) }) {
				found = true
				return fs.SkipAll
			}
			return err
		})
		return found, err
	}
}

func goFinder(root string, areaOf *areas.Map) func(folder, area string) bool {
	return func(folder, area string) bool {
		files, _ := filepath.Glob(filepath.Join(root, folder, "*.go"))
		if !areas.Mixed(folder) {
			return len(files) > 0
		}
		return slices.ContainsFunc(files, func(f string) bool {
			rel := relTo(root, f)
			// A shared file outlives the code of its area.
			return !strings.HasSuffix(f, "_test.go") && areas.Shared[rel] == "" && areaOf.File(rel) == area
		})
	}
}

func readTree(root string) (ledgerTree, error) {
	t := ledgerTree{tests: map[string]string{}, rustTest: rustTestFinder(root)}
	areaOf := areas.New()
	t.hasGo = goFinder(root, areaOf)
	t.stays = areas.Stays
	pkgs, err := listPackages(root)
	if err != nil {
		return t, err
	}
	list, err := unitTestList(root, areaOf, pkgs)
	if err != nil {
		return t, err
	}
	for _, u := range list {
		if u.Area == "" {
			return t, fmt.Errorf("no area for %s (add to coremap/areas)", u.Package)
		}
		if moves(u.Area) {
			t.tests[u.Package+"."+u.Name] = u.Area
		}
	}
	if t.testdata, err = movingTestdata(root, areaOf); err != nil {
		return t, err
	}
	t.flows, err = flowTestNames(root)
	return t, err
}

func readLedger(dir string) ([]ledgerRow, []string, error) {
	files, err := filepath.Glob(filepath.Join(dir, "*.txt"))
	if err != nil {
		return nil, nil, err
	}
	var rows []ledgerRow
	var problems []string
	for _, f := range files {
		r, p, err := parseLedger(f)
		if err != nil {
			return nil, nil, err
		}
		rows, problems = append(rows, r...), append(problems, p...)
	}
	return rows, problems, nil
}

func inPackage(name, pkg string) bool {
	p, _ := splitTest(name)
	if isTestdata(name) {
		p = path.Dir(name)
	}
	rel, err := filepath.Rel(pkg, p)
	return err == nil && filepath.IsLocal(rel)
}

func ledger(w io.Writer, args []string) error {
	fl := flag.NewFlagSet("ledger", flag.ContinueOnError)
	phase := fl.String("phase", "", "also fail on open rows of this phase")
	pkg := fl.String("package", "", "print the rows of this package folder and those below it")
	if err := fl.Parse(args); err != nil {
		return err
	}
	if *phase != "" && !slices.Contains(portPhases, *phase) {
		return fmt.Errorf("unknown phase %q", *phase)
	}
	root, err := moduleRoot()
	if err != nil {
		return err
	}
	tree, err := readTree(root)
	if err != nil {
		return err
	}
	rows, problems, err := readLedger(filepath.Join(root, ledgerDir))
	if err != nil {
		return err
	}
	found, err := checkLedger(rows, tree)
	if err != nil {
		return err
	}
	problems = append(problems, found...)
	for _, r := range rows {
		if r.phase == *phase && r.word == "port" {
			problems = append(problems, r.file+": "+r.name+": still open")
		}
	}
	if *phase == "P1027" {
		for _, dir := range slices.Sorted(maps.Keys(areas.WaitsP1027)) {
			problems = append(problems, "areas.WaitsP1027: "+dir+": still listed")
		}
	}
	if *pkg != "" {
		printPackage(w, rows, tree, strings.Trim(*pkg, "/"))
	}
	for _, p := range problems {
		fmt.Fprintln(w, p)
	}
	printSummary(w, rows, len(tree.tests))
	if len(problems) > 0 {
		return errors.New("see the findings above")
	}
	return nil
}

func printPackage(w io.Writer, rows []ledgerRow, tree ledgerTree, pkg string) {
	tests := 0
	for name := range tree.tests {
		if inPackage(name, pkg) {
			tests++
		}
	}
	fmt.Fprintf(w, "%s: %d moving tests\n", pkg, tests)
	for _, r := range rows {
		if inPackage(r.name, pkg) {
			fmt.Fprintln(w, strings.TrimSpace(r.name+": "+r.phase+" "+r.word+" "+r.args))
		}
	}
}

func printSummary(w io.Writer, rows []ledgerRow, moving int) {
	words, phases := map[string]int{}, map[string]int{}
	tests := 0
	for _, r := range rows {
		if isTestdata(r.name) {
			continue
		}
		tests++
		words[r.word]++
		phases[r.phase]++
	}
	fmt.Fprintf(w, "%d moving tests, %d rows: %s\n", moving, tests, strings.Join(ranked(words), ", "))
	keys := sortedKeys(phases)
	for i, k := range keys {
		keys[i] = k + " " + itoa(phases[k])
	}
	fmt.Fprintf(w, "by phase: %s\n", strings.Join(keys, ", "))
}
