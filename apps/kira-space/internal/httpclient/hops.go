package httpclient

import "net/http"

type hopLogCtxKey struct{}

// hopLog is one Send's redirect record, installed on sendCtx and inherited across redirect hops
// (net/http builds each next request with ctx: ireq.ctx). checkRedirect closes the open hop; it and
// Send both run on the caller's goroutine inside client.Do, so no lock.
type hopLog struct {
	hops []RedirectHop // open hop last; its Status is set when it closes
}

func newHopLog(url string) *hopLog { return &hopLog{hops: []RedirectHop{{URL: url}}} }

// closeHop: resp is the redirect that ended the open hop, nextURL the request about to be issued.
func (l *hopLog) closeHop(resp *http.Response, nextURL string) {
	l.hops[len(l.hops)-1].Status = resp.StatusCode
	l.hops = append(l.hops, RedirectHop{URL: nextURL})
}

// redirectHops is every closed hop; non-nil empty when no redirect happened.
func (l *hopLog) redirectHops() []RedirectHop {
	out := make([]RedirectHop, len(l.hops)-1)
	copy(out, l.hops[:len(l.hops)-1])
	return out
}
