package main

import "strings"

// checkPasses compares the passes against the empty backend with the listed ones, for the packages
// that ran.
func (r testRun) checkPasses(exempt map[string]string) findings {
	out := findings{}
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
