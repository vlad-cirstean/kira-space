package httpclient

import (
	"fmt"
	"net/http"
	"net/http/cookiejar"
	"sync"

	"golang.org/x/net/publicsuffix"
)

// jarMu guards sharedJar itself (not its own internal state, which cookiejar.Jar already
// synchronises) — ClearJar replaces the variable wholesale, and a concurrent send may be reading
// it via jarFor at the same instant.
var (
	jarMu     sync.RWMutex
	sharedJar = mustJar()
)

// mustJar builds a fresh, empty, publicsuffix-backed jar. publicsuffix.List is not optional:
// cookiejar.New(nil) accepts a Set-Cookie for Domain=com and replays it to every .com host (the
// stdlib's own documented warning). golang.org/x/net is already in go.sum as an indirect
// dependency; this promotes it to direct. BSD-3-Clause, fully open source.
func mustJar() *cookiejar.Jar {
	jar, err := cookiejar.New(&cookiejar.Options{PublicSuffixList: publicsuffix.List})
	if err != nil {
		// cookiejar.New's only error path is a nil Options, which cannot happen here.
		panic(fmt.Sprintf("httpclient: cookie jar: %v", err))
	}
	return jar
}

// currentJar reads sharedJar under jarMu — the one accessor jarFor and ClearJar
// go through, so ClearJar's wholesale replacement is never read half-torn.
func currentJar() *cookiejar.Jar {
	jarMu.RLock()
	defer jarMu.RUnlock()
	return sharedJar
}

// jarFor picks the jar one send uses — sharedJar: one app-wide, in-memory
// jar for the process's lifetime, host-keyed by the stdlib, so two environments pointing at
// different hosts can never share a session cookie; two environments pointing at the *same* host
// deliberately do, which is what a cookie jar means. Not persisted to SQLite, not per-tab, not
// per-environment.
func jarFor(r resolved) http.CookieJar {
	switch {
	case !r.useJar:
		return nil
	case r.ephemeral:
		// P71 incognito: cookies still work across this send's own redirect chain, nothing is
		// retained afterwards — a throwaway jar, never the shared one.
		return mustJar()
	default:
		return currentJar()
	}
}

// ClearJar replaces the shared jar wholesale — the stdlib jar has no Clear.
func ClearJar() {
	jarMu.Lock()
	defer jarMu.Unlock()
	sharedJar = mustJar()
}
