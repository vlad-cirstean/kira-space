package httpclient

import (
	"fmt"
	"net/http"
	"net/http/cookiejar"
	"sync"

	"golang.org/x/net/publicsuffix"
)

// jarMu guards sharedJar itself (cookiejar.Jar synchronises its own state): ClearJar replaces the variable while a
// concurrent send may read it via jarFor.
var (
	jarMu     sync.RWMutex
	sharedJar = mustJar()
)

// mustJar builds a fresh, empty, publicsuffix-backed jar: cookiejar.New(nil) accepts a Set-Cookie for Domain=com and
// replays it to every .com host. golang.org/x/net is BSD-3-Clause.
func mustJar() *cookiejar.Jar {
	jar, err := cookiejar.New(&cookiejar.Options{PublicSuffixList: publicsuffix.List})
	if err != nil {
		// cookiejar.New's only error path is a nil Options, which cannot happen here.
		panic(fmt.Sprintf("httpclient: cookie jar: %v", err))
	}
	return jar
}

// currentJar reads sharedJar under jarMu, so ClearJar's wholesale replacement is never read half-torn.
func currentJar() *cookiejar.Jar {
	jarMu.RLock()
	defer jarMu.RUnlock()
	return sharedJar
}

// jarFor picks the jar one send uses: sharedJar, one app-wide in-memory jar host-keyed by the stdlib, so environments
// with different hosts never share a session cookie and those with the same host deliberately do.
func jarFor(r resolved) http.CookieJar {
	switch {
	case !r.useJar:
		return nil
	case r.ephemeral:
		// incognito: cookies work within this send's redirect chain and nothing is retained after (a throwaway jar).
		return mustJar()
	default:
		return currentJar()
	}
}

// ClearJar replaces the shared jar wholesale; the stdlib jar has no Clear.
func ClearJar() {
	jarMu.Lock()
	defer jarMu.Unlock()
	sharedJar = mustJar()
}
