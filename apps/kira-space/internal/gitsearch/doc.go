// Package gitsearch is G23's port of upstream's server-side half of §7.8 search
// (docs/HISTORY.md (v1.3 G23)): compiling a wire SearchQueryParams into a matcher and running
// it over a streaming, cancellable, time-boxed `git log` tail scan.
//
// # One dialect
//
// The loaded-row scan in the webview (packages/git-core/src/search/query.ts) is JS RegExp. The
// tail scan here runs regexp2 in ECMAScript mode without the Unicode option, which is JS RegExp
// without the `u` flag, on the pattern source compileQuery builds (query.go's patternSource). Both
// halves share one dialect, so no translation layer and no conformance corpus exist: lookahead,
// lookbehind and backreferences run here too.
//
// Known divergence, regex mode only: regexp2 matches runes, V8 without `u` matches UTF-16 code
// units, so an astral character (emoji) can differ for `.`, negated classes and surrogate escapes.
//
// regexp2 backtracks. Every match carries MatchTimeout equal to the scan budget; a timed-out match
// ends the scan incomplete (Result.Complete false), never an error.
package gitsearch
