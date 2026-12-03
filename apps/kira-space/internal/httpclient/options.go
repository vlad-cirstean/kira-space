package httpclient

import (
	"crypto/tls"
	"fmt"
	"net/http"
	"net/url"
	"strings"
	"sync"
	"time"
)

// Options is one send's resolved configuration; nil fields mean the default, never zero (which
// would turn SSLVerify off).
type Options struct {
	HTTPVersion      *string `json:"httpVersion,omitempty"` // "1.1" | "2"
	RequestTimeoutMs *int    `json:"requestTimeoutMs,omitempty"`
	MaxResponseMb    *int    `json:"maxResponseMb,omitempty"`
	SSLVerify        *bool   `json:"sslVerify,omitempty"`
	FollowRedirects  *bool   `json:"followRedirects,omitempty"`
	MaxRedirects     *int    `json:"maxRedirects,omitempty"`
	DisableCookieJar *bool   `json:"disableCookieJar,omitempty"`
	// Ephemeral routes this send's cookies to a throwaway jar (incognito); never in Settings.
	Ephemeral bool `json:"ephemeral,omitempty"`
	// WireMask is built from stage 2 secrets so capWireText masks before truncating, as a cut
	// secret would leave an unmasked prefix.
	WireMask *strings.Replacer `json:"-"`
	// RedirectGuard vets each redirect target; an error fails the send. Only the agent path sets
	// it.
	RedirectGuard func(next *url.URL) error `json:"-"`
}

type resolved struct {
	http1            bool
	timeout          time.Duration // 0 = none
	maxResponseBytes int64         // 0 = unlimited
	sslVerify        bool
	followRedirects  bool
	maxRedirects     int
	useJar           bool
	ephemeral        bool
	redirectGuard    func(next *url.URL) error
}

// normalize clamps every field to settings.ts's ranges; defaults must equal
// model.DefaultSettings().Api, as neither package may import the other.
func (o Options) normalize() resolved {
	r := resolved{
		http1:            false,
		timeout:          0,
		maxResponseBytes: 5 * 1024 * 1024,
		sslVerify:        true,
		followRedirects:  true,
		maxRedirects:     10,
		useJar:           false,
		ephemeral:        o.Ephemeral,
		redirectGuard:    o.RedirectGuard,
	}
	if o.HTTPVersion != nil {
		r.http1 = *o.HTTPVersion == "1.1"
	}
	if o.RequestTimeoutMs != nil {
		ms := min(max(*o.RequestTimeoutMs, 0), 3_600_000)
		if ms == 0 {
			r.timeout = 0
		} else {
			r.timeout = time.Duration(ms) * time.Millisecond
		}
	}
	if o.MaxResponseMb != nil {
		mb := min(max(*o.MaxResponseMb, 0), 2048)
		if mb == 0 {
			r.maxResponseBytes = 0
		} else {
			r.maxResponseBytes = int64(mb) * 1024 * 1024
		}
	}
	if o.SSLVerify != nil {
		r.sslVerify = *o.SSLVerify
	}
	if o.FollowRedirects != nil {
		r.followRedirects = *o.FollowRedirects
	}
	if o.MaxRedirects != nil {
		r.maxRedirects = min(max(*o.MaxRedirects, 0), 100)
	}
	if o.DisableCookieJar != nil {
		r.useJar = !*o.DisableCookieJar
	}
	return r
}

// maxResponseHeaderBytes bounds one response's header block.
const maxResponseHeaderBytes = 1 << 20

// transportKey holds the only two fields that change how a *http.Transport is built, so connection
// reuse survives per-send Options.
type transportKey struct {
	http1      bool
	skipVerify bool
}

var (
	transportsMu sync.Mutex
	transports   = map[transportKey]*http.Transport{}
)

func transportFor(k transportKey) *http.Transport {
	transportsMu.Lock()
	defer transportsMu.Unlock()
	if tr, ok := transports[k]; ok {
		return tr
	}
	tr := http.DefaultTransport.(*http.Transport).Clone()
	tr.MaxResponseHeaderBytes = maxResponseHeaderBytes
	p := new(http.Protocols)
	p.SetHTTP1(true)
	if !k.http1 {
		p.SetHTTP2(true)
	}
	// SetUnencryptedHTTP2 stays off deliberately: HTTP/2 negotiates via ALPN on https:// only; do
	// not "fix" this into h2c.
	tr.Protocols = p
	if k.skipVerify {
		// The only place certificate verification turns off: an explicit "SSL certificate
		// verification: off", with a warning chip.
		tr.TLSClientConfig = &tls.Config{InsecureSkipVerify: true} //nolint:gosec
	}
	transports[k] = tr
	return tr
}

func checkRedirectFor(r resolved) func(*http.Request, []*http.Request) error {
	return func(req *http.Request, via []*http.Request) error {
		if !r.followRedirects {
			return http.ErrUseLastResponse
		}
		if len(via) > r.maxRedirects { // via[0] is the original request, not a redirect
			return fmt.Errorf("httpclient: stopped after %d redirects", r.maxRedirects)
		}
		if r.redirectGuard != nil {
			if err := r.redirectGuard(req.URL); err != nil {
				return err
			}
		}
		if hl, _ := req.Context().Value(hopLogCtxKey{}).(*hopLog); hl != nil && req.Response != nil {
			// req.Response is readable only here; req is the next request, so its URL addresses the
			// hop opened.
			hl.closeHop(req.Response, req.URL.String())
		}

		// net/http replays custom headers (X-Api-Key) on every hop, stripping only standard auth
		// ones on a host change; compare against via[0], since A -> B -> B carries A's headers.
		if len(via) > 0 {
			stripOnOriginChange(req, via[0].URL)
		}
		return nil
	}
}

// stripOnOriginChange drops what must not follow a redirect leaving origin's host, port or scheme
// security level.
func stripOnOriginChange(req *http.Request, origin *url.URL) {
	crossHost := !sameRedirectHost(origin, req.URL)
	portChange := isPortChange(origin, req.URL)
	downgrade := isSchemeDowngrade(origin, req.URL)
	if crossHost || portChange || downgrade {
		if names, ok := req.Context().Value(redirectHeaderNamesCtxKey{}).([]string); ok {
			for _, name := range names {
				req.Header.Del(name)
			}
		}
	}
	if portChange {
		// Same hostname, other service: net/http keeps the credential headers.
		for _, h := range []string{"Authorization", "WWW-Authenticate", "Cookie", "Cookie2"} {
			req.Header.Del(h)
		}
	}
	if downgrade {
		// An https -> http downgrade on the same host passes net/http's host check, so
		// Authorization and Cookie would reach the plaintext hop unless stripped.
		req.Header.Del("Authorization")
		req.Header.Del("Cookie")
	}
}
