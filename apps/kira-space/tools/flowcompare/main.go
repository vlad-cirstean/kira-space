// Command flowcompare shows that converting the flow tests lost no test and no check.
//
//	bun run flows:compare [base]            compare the tree with base (default: the chapter start)
//	bun run flows:compare empty <package>...  run tests against the empty backend; none may pass
//	bun run flows:compare pending <package>...  run tests against the Rust backend; see the list
package main

import (
	"errors"
	"fmt"
	"io"
	"os"
	"path/filepath"
	"slices"
	"sort"
	"strings"

	"github.com/kirathecat/kira-studio/internal/flowtest"
)

func main() {
	err := run(os.Args[1:], os.Stdout)
	if err != nil {
		fmt.Fprintln(os.Stderr, "flowcompare:", err)
		os.Exit(1)
	}
}

var errFindings = errors.New("see the findings above")

func run(args []string, w io.Writer) error {
	rootOut, err := git(".", "rev-parse", "--show-toplevel")
	if err != nil {
		return err
	}
	root := strings.TrimSpace(string(rootOut))
	if len(args) > 0 {
		switch args[0] {
		case "empty":
			return checkEmpty(root, args[1:], w)
		case "pending":
			return checkPendingList(root, args[1:], w)
		}
	}
	base, err := baseCommit(root, args)
	if err != nil {
		return err
	}
	return checkTree(root, base, w)
}

// baseCommit is the given commit, else where the chapter branched off main.
func baseCommit(root string, args []string) (string, error) {
	if len(args) > 0 {
		return args[0], nil
	}
	out, err := git(root, "merge-base", "HEAD", "origin/main")
	if err != nil {
		out, err = git(root, "merge-base", "HEAD", "main")
	}
	return strings.TrimSpace(string(out)), err
}

func checkTree(root, base string, w io.Writer) error {
	old, err := baseSources(root, base)
	if err != nil {
		return err
	}
	if len(old) == 0 {
		return fmt.Errorf("%s has no flow tests", base)
	}
	tree, err := treeSources(filepath.Join(root, flowsDir))
	if err != nil {
		return err
	}
	oldShared, err := baseHelpers(root, base)
	if err != nil {
		return err
	}
	shared, err := treeHelpers(root)
	if err != nil {
		return err
	}
	found, err := compare(old, tree, oldShared, shared)
	if err != nil {
		return err
	}
	contracts, err := changedContracts(root, base)
	if err != nil {
		return err
	}
	for _, key := range contracts {
		found.add(key, "contract file changed")
	}
	exempt, err := flowtest.ReadExempt(filepath.Join(root, flowsDir, "compare-exempt.txt"))
	if err != nil {
		return err
	}
	return report(w, excuse(found, exempt), "compared with "+base)
}

// excuse drops the listed findings and reports each line that excuses nothing.
func excuse(found findings, exempt map[string]string) findings {
	for key := range exempt {
		if found[key] == nil {
			found.add(key, "stale exempt line: nothing to excuse")
		} else {
			delete(found, key)
		}
	}
	return found
}

func checkEmpty(root string, packages []string, w io.Writer) error {
	if len(packages) == 0 {
		return errors.New("empty: name the packages to run")
	}
	exempt, err := flowtest.ReadExempt(filepath.Join(root, flowsDir, "empty-exempt.txt"))
	if err != nil {
		return err
	}
	declared, err := declaredTests(root, packages)
	if err != nil {
		return err
	}
	res, err := runTests(root, "empty", packages, nil, w)
	if err != nil {
		return err
	}
	return report(w, res.checkPasses(exempt, declared), "against the empty backend")
}

func checkPendingList(root string, packages []string, w io.Writer) error {
	if len(packages) == 0 {
		return errors.New("pending: name the packages to run")
	}
	listed, err := flowtest.ReadExempt(filepath.Join(root, flowsDir, "pending-rust.txt"))
	if err != nil {
		return err
	}
	declared, err := declaredTests(root, packages)
	if err != nil {
		return err
	}
	res, err := runTests(root, "rust", packages, nil, w)
	if err != nil {
		return err
	}
	refSkips, err := skipsOnReference(root, res, packages, w)
	if err != nil {
		return err
	}
	return report(w, res.checkPending(listed, declared, refSkips), "against the Rust backend")
}

func report(w io.Writer, found findings, what string) error {
	keys := make([]string, 0, len(found))
	for k := range found {
		keys = append(keys, k)
	}
	sort.Strings(keys)
	for _, k := range keys {
		for _, line := range slices.Compact(found[k]) {
			fmt.Fprintf(w, "%s: %s\n", k, line)
		}
	}
	if len(keys) > 0 {
		fmt.Fprintf(w, "%d names with findings, %s\n", len(keys), what)
		return errFindings
	}
	fmt.Fprintf(w, "no findings, %s\n", what)
	return nil
}
