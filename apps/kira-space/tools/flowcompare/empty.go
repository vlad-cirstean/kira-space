package main

import "strings"

// checkPasses compares the passes against the empty backend with the listed ones, for the packages
// that ran. declared holds every test of those packages: one with no result proved nothing.
func (r testRun) checkPasses(exempt map[string]string, declared map[string]bool) findings {
	out := findings{}
	for _, pkg := range r.unexplained() {
		out.add(pkg, "the package failed with no failing test")
	}
	for key := range declared {
		if r.results[key] == "" {
			out.add(key, "did not finish")
		}
	}
	for key, result := range r.results {
		if result == passed && exempt[key] == "" {
			out.add(key, "passes against the empty backend")
		}
	}
	for key := range exempt {
		pkg, _, _ := strings.Cut(key, ".")
		if r.ran[pkg] && r.results[key] != passed {
			out.add(key, "listed as passing against the empty backend, but does not pass")
		}
	}
	return out
}
