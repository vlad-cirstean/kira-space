// Package gitsearch compiles a wire SearchQueryParams into a matcher and runs it over a streaming,
// cancellable, time-boxed `git log` tail scan.
//
// The scan runs regexp2 in ECMAScript mode without the Unicode option (JS RegExp without `u`) on
// compileQuery's patternSource. Known divergence, regex mode only: regexp2 matches runes, V8 without `u`
// matches UTF-16 code units, so astral characters (emoji) can differ for `.`, negated classes and surrogate
// escapes.
//
// Every match carries MatchTimeout equal to the scan budget; a timed-out match ends the scan incomplete
// (Result.Complete false), never an error.
package gitsearch
