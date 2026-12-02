// Package gitsearch is G23's port of upstream's server-side half of search (docs/HISTORY.md (v1.3
// G23)): compiling a wire SearchQueryParams into a matcher and running it over a streaming,
// cancellable, time-boxed `git log` tail scan.
//
// The tail scan here runs regexp2 in ECMAScript mode without the Unicode option, which is JS RegExp
// without the `u` flag, on the pattern source compileQuery builds (query.go's patternSource).
//
// Known divergence, regex mode only: regexp2 matches runes, V8 without `u` matches UTF-16 code
// units, so an astral character (emoji) can differ for `.`, negated classes and surrogate escapes.
//
// Every match carries MatchTimeout equal to the scan budget; a timed-out match ends the scan
// incomplete (Result.Complete false), never an error.
package gitsearch
