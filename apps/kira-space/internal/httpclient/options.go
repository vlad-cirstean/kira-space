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

// Options is one send's resolved configuration. Every field is a pointer; nil means this package's default, never the
// zero value (which would turn SSLVerify off). bridge/http.go always passes it fully populated.
type Options struct {
	HTTPVersion      *string `json:"httpVersion,omitempty"` // "1.1" | "2"
	RequestTimeoutMs *int    `json:"requestTimeoutMs,omitempty"`
	MaxResponseMb    *int    `json:"maxResponseMb,omitempty"`
	SSLVerify        *bool   `json:"sslVerify,omitempty"`
	FollowRedirects  *bool   `json:"followRedirects,omitempty"`
	MaxRedirects     *int    `json:"maxRedirects,omitempty"`
	DisableCookieJar *bool   `json:"disableCookieJar,omitempty"`
	// Ephemeral routes this send's cookies to a throwaway jar (incognito tab, set by bridge/http.go); never in Settings.
	Ephemeral bool `json:"ephemeral,omitempty"`
	// WireMask is built by bridge/http.go from the stage 2 secrets so capWireText masks before it truncates (a cut
	// through a secret would leave an unmasked prefix); a stdlib Replacer keeps apivars out of httpclient. Never from IPC JSON.
	WireMask *strings.Replacer `json:"-"`
	// RedirectGuard vets each redirect target before it is followed; an error stops the chain and
	// fails the send. Only the agent request path sets it. Never populated from IPC JSON.
	RedirectGuard func(next *url.URL) error `json:"-"`
}

// resolved is Options with every field decided and clamped. Nothing below this line reads Options.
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

// normalize resolves every field, clamping to settings.ts's range constants (out-of-range values come only from
// hand-edited or stored rows). Defaults must equal model.DefaultSettings().Api field for field; neither package may import the other.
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

// transportKey holds the only two resolved fields that change how a *http.Transport is built; redirects, jar
// and timeout vary per *http.Client, so connection reuse survives per-send Options.
type transportKey struct {
	http1      bool
	skipVerify bool
}

var (
	transportsMu sync.Mutex
	transports   = map[transportKey]*http.Transport{}
)

// transportFor returns the cached transport for k, building it once lazily — at most four ever
// exist (2 HTTP-version choices x 2 TLS-verify choices).
func transportFor(k transportKey) *http.Transport {
	transportsMu.Lock()
	defer transportsMu.Unlock()
	if tr, ok := transports[k]; ok {
		return tr
	}
	// Clone keeps DefaultTransport's dial, TLS-handshake and idle timeouts; a bare Transport has none.
	tr := http.DefaultTransport.(*http.Transport).Clone()
	// A hostile endpoint can otherwise stream 10 MiB of headers (Set-Cookie) per hop into the
	// history snapshot.
	tr.MaxResponseHeaderBytes = maxResponseHeaderBytes
	p := new(http.Protocols)
	p.SetHTTP1(true)
	if !k.http1 {
		p.SetHTTP2(true)
	}
	// SetUnencryptedHTTP2 stays off deliberately: HTTP/2 negotiates over ALPN on https:// only,
	// which is today's behaviour and what the setting means — do not "fix" this into h2c.
	tr.Protocols = p
	if k.skipVerify {
		// The only place that turns certificate verification off: reachable only from an explicit per-request or global
		// "SSL certificate verification: off", with a warning chip while off (RequestSettingsPane.vue).
		tr.TLSClientConfig = &tls.Config{InsecureSkipVerify: true} //nolint:gosec
	}
	transports[k] = tr
	return tr
}

// checkRedirectFor is checkRedirect (client.go) closed over one send's resolved redirect policy; only the
// follow-redirects gate and the max-redirects bound vary per send.
func checkRedirectFor(r resolved) func(*http.Request, []*http.Request) error {
	return func(req *http.Request, via []*http.Request) error {
		if !r.followRedirects {
			// Before closeHop below: net/http returns the 3xx itself as the response, so it is the
			// final hop, not a redirect; closing it would list it in Redirects.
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
			// req.Response (the redirect that ended this hop) is readable here and nowhere else;
			// req is the next request about to be issued, so its URL addresses the hop opened.
			hl.closeHop(req.Response, req.URL.String())
		}

		// net/http re-copies every header from the original request onto each hop, stripping only Authorization/WWW-Authenticate/
		// Cookie/Cookie2 on a host change, so custom headers (X-Api-Key, PRIVATE-TOKEN) would replay a secret to another host.
		// Every hop is compared against via[0], not the previous one (A -> B -> B is same-host relative to B but the headers came from A).
		if len(via) > 0 {
			stripOnOriginChange(req, via[0].URL)
		}
		return nil
	}
}

// stripOnOriginChange drops what must not follow a redirect that leaves origin's host, port or
// scheme security level.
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
		// An https -> http downgrade on the same host passes net/http's isDomainOrSubdomain check (it ignores scheme), so
		// Authorization and Cookie would survive to the plaintext hop unless stripped here.
		req.Header.Del("Authorization")
		req.Header.Del("Cookie")
	}
}
