package main

import (
	"fmt"
	"slices"
	"sort"
	"time"
)

// findings are the losses by key: "package.Test" or "contract/file".
type findings map[string][]string

func (f findings) add(key, format string, args ...any) {
	f[key] = append(f[key], fmt.Sprintf(format, args...))
}

// compare reports what the tree's flow tests no longer check that the base's did.
func compare(base, tree sources, baseShared, treeShared []byte) (findings, error) {
	out := findings{}
	now := tree.byPackage()
	for pkg, files := range base.byPackage() {
		old, err := testsOf(files, baseShared)
		if err != nil {
			return nil, fmt.Errorf("base %s: %w", pkg, err)
		}
		cur, err := testsOf(now[pkg], treeShared)
		if err != nil {
			return nil, fmt.Errorf("%s: %w", pkg, err)
		}
		for name, was := range old {
			key := pkg + "." + name
			if is := cur[name]; is != nil {
				testLosses(out, key, was, is)
			} else {
				out.add(key, "test is gone")
			}
		}
		delete(now, pkg)
		addNewSkips(out, pkg, old, cur)
	}
	for pkg, files := range now {
		cur, err := testsOf(files, treeShared)
		if err != nil {
			return nil, fmt.Errorf("%s: %w", pkg, err)
		}
		addNewSkips(out, pkg, nil, cur)
	}
	for _, v := range out {
		sort.Strings(v)
	}
	return out, nil
}

func addNewSkips(out findings, pkg string, old, cur map[string]*facts) {
	for name, is := range cur {
		if old[name] == nil && is.skips > 0 {
			out.add(pkg+"."+name, "new test skips")
		}
	}
}

func testLosses(out findings, key string, was, is *facts) {
	for _, m := range []struct {
		what     string
		was, now map[string]int
	}{{"subtest", was.subtests, is.subtests}, {"assertion", was.messages, is.messages}, {"contract value", was.contracts, is.contracts}} {
		for name, n := range m.was {
			if m.now[name] < n {
				out.add(key, "%s gone: %q (%d, was %d)", m.what, name, m.now[name], n)
			}
		}
	}
	if is.unnamed < was.unnamed {
		out.add(key, "fewer unnamed checks: %d, was %d", is.unnamed, was.unnamed)
	}
	if is.skips > was.skips {
		out.add(key, "new skip: %d, was %d", is.skips, was.skips)
	}
	if d, ok := longer(was.waits, is.waits); ok {
		out.add(key, "a wait of %s is longer now", d)
	}
	if is.constraint != was.constraint && is.constraint != "" {
		out.add(key, "new build constraint: %s", is.constraint)
	}
}

// longer matches every old limit to a new one no larger. An old limit left without a match while
// larger ones remain was raised; one left with nothing was removed, which the check counts catch.
// Both lists are sorted.
func longer(was, is []time.Duration) (time.Duration, bool) {
	rest := slices.Clone(is)
	for _, d := range was {
		if len(rest) == 0 {
			return 0, false
		}
		if rest[0] > d {
			return d, true
		}
		rest = rest[1:]
	}
	return 0, false
}
