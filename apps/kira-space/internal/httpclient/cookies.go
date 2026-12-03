package httpclient

import (
	"fmt"
	"net/http"
	"net/http/cookiejar"
	"sync"

	"golang.org/x/net/publicsuffix"
)

// jarMu guards sharedJar itself (cookiejar.Jar syncs its own state): ClearJar replaces it while a
// send may read it.
var (
	jarMu     sync.RWMutex
	sharedJar = mustJar()
)

// mustJar builds an empty publicsuffix-backed jar: cookiejar.New(nil) accepts Set-Cookie for
// Domain=com and replays it to every .com host.
func mustJar() *cookiejar.Jar {
	jar, err := cookiejar.New(&cookiejar.Options{PublicSuffixList: publicsuffix.List})
	if err != nil {
		// cookiejar.New's only error path is a nil Options, which cannot happen here.
		panic(fmt.Sprintf("httpclient: cookie jar: %v", err))
	}
	return jar
}

// currentJar reads sharedJar under jarMu, so ClearJar's replacement is never half-read.
func currentJar() *cookiejar.Jar {
	jarMu.RLock()
	defer jarMu.RUnlock()
	return sharedJar
}

// jarFor picks one send's jar: sharedJar, an app-wide in-memory jar keyed by host, so only
// same-host environments share cookies.
func jarFor(r resolved) http.CookieJar {
	switch {
	case !r.useJar:
		return nil
	case r.ephemeral:
		// incognito: cookies work within this send's redirect chain, nothing is retained.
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
