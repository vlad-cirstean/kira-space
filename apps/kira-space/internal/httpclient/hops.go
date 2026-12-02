package httpclient

import (
	"net/http"
	"net/http/httptrace"
	"net/textproto"
	"sync"
)

type hopLogCtxKey struct{}

// hopLog is one Send's per-hop record, installed on sendCtx and inherited across redirect hops
// (net/http builds each next request with ctx: ireq.ctx); checkRedirect closes a hop and opens
// the next. mu: WroteHeaderField runs on the transport's write goroutine while checkRedirect and
// Send run on the caller's.
type hopLog struct {
	mu       sync.Mutex
	hops     []hopRecord
	received []Cookie
}

type hopRecord struct {
	status int
	url    string
	// sentCookieValues is every Cookie header value WroteHeaderField saw written on this hop: the
	// jar injects Cookie inside net/http, after CheckRedirect, so nowhere else shows what went out.
	sentCookieValues []string
}

// newHopLog opens hop 0 with the original request's URL.
func newHopLog(url string) *hopLog {
	return &hopLog{hops: []hopRecord{{url: url}}}
}

// closeHop is checkRedirect's call: resp is the redirect that ended the current hop, nextURL the
// request about to be issued.
func (l *hopLog) closeHop(resp *http.Response, nextURL string) {
	l.mu.Lock()
	defer l.mu.Unlock()
	i := len(l.hops) - 1
	l.hops[i].status = resp.StatusCode
	l.received = append(l.received, receivedCookiesFromHeader(resp.Header, i)...)
	l.hops = append(l.hops, hopRecord{url: nextURL})
}

// finishFinal records the final hop's Set-Cookie headers; the final hop is not in Redirects.
func (l *hopLog) finishFinal(resp *http.Response) {
	l.mu.Lock()
	defer l.mu.Unlock()
	i := len(l.hops) - 1
	l.hops[i].status = resp.StatusCode
	l.received = append(l.received, receivedCookiesFromHeader(resp.Header, i)...)
}

// redirectHops projects every hop but the last; non-nil empty when no redirect happened.
func (l *hopLog) redirectHops() []RedirectHop {
	l.mu.Lock()
	defer l.mu.Unlock()
	out := make([]RedirectHop, 0, len(l.hops)-1)
	for _, h := range l.hops[:len(l.hops)-1] {
		out = append(out, RedirectHop{Status: h.status, URL: h.url})
	}
	return out
}

// sentCookies parses every written Cookie header value, tagged with the hop it went out on.
func (l *hopLog) sentCookies() []Cookie {
	l.mu.Lock()
	defer l.mu.Unlock()
	var out []Cookie
	for i, h := range l.hops {
		for _, v := range h.sentCookieValues {
			out = append(out, sentCookiesFromHeaderValue(v, i)...)
		}
	}
	return out
}

// receivedCookies copies the accumulated Set-Cookie cookies; nil when none (omitempty).
func (l *hopLog) receivedCookies() []Cookie {
	l.mu.Lock()
	defer l.mu.Unlock()
	if len(l.received) == 0 {
		return nil
	}
	out := make([]Cookie, len(l.received))
	copy(out, l.received)
	return out
}

// trace records each written Cookie header on the open hop. No hook can fail a send.
func (l *hopLog) trace() *httptrace.ClientTrace {
	return &httptrace.ClientTrace{
		WroteHeaderField: func(key string, value []string) {
			if textproto.CanonicalMIMEHeaderKey(key) != "Cookie" {
				return
			}
			l.mu.Lock()
			defer l.mu.Unlock()
			h := &l.hops[len(l.hops)-1]
			h.sentCookieValues = append(h.sentCookieValues, value...)
		},
	}
}
