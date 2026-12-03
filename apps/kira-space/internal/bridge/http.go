package bridge

import (
	"context"
	"errors"
	"fmt"
	"log/slog"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapterhost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/apivars"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appcore"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/httpclient"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// HttpService is P2's one new bound service: a single outbound HTTP request run through the
// *existing* op scheduler the DB adapters already use — no new scheduler, no new op log, no new
// cancel path.
type HttpService struct {
	Deps appcore.Deps
}

// HttpSendArgs carries httpclient.Request's fields plus the op-log addressing every op needs (OpID
// minted by the renderer, exactly as every data-plane op's already is; TabID so the Operations
// panel can resolve a tab column for a connectionless op).
type HttpSendArgs struct {
	OpID          string              `json:"opId"`
	TabID         string              `json:"tabId"`
	Method        string              `json:"method"`
	URL           string              `json:"url"`
	Headers       []httpclient.Header `json:"headers"`
	Body          httpclient.Body     `json:"body"`
	CollectionID  string              `json:"collectionId"`
	EnvironmentID string              `json:"environmentId"`
	// ItemID is the saved request this tab is bound to, or "" for a scratch tab — supplied by
	// state.ts's send() as tab.state.itemId ?? '' (the tab already knows it, http.ts:208), and used
	// for exactly one thing, recording a response-history entry under the right scope.
	ItemID string `json:"itemId"`
	// Incognito is: mirrors ItemID's optional-on-the-TS-side shape (default false on the zero
	// value).
	Incognito bool `json:"incognito"`
	// Options is P90 item 1: per-request overrides, every field nil for "inherit the global
	// default". Resolved against the persisted settings below, never used as sent.
	Options httpclient.Options `json:"options"`
}

// Send runs one request through Host.RunOp with ConnectionID: nil (RunOp and CancelOp self-guard on nil).
// ctx is Wails-injected, so closing the window aborts via CancelWindowCalls; RunOp derives a cancellable
// context that the Stop button's opsCancel cancels.
func (s *HttpService) Send(ctx context.Context, args HttpSendArgs) (httpclient.Response, error) {
	if args.OpID == "" {
		return httpclient.Response{}, ipcerr.Required("opId")
	}
	if args.TabID == "" {
		return httpclient.Response{}, ipcerr.Required("tabId")
	}

	// P90: the globals are read once per send, from the same repo the Settings dialog writes —
	// resolveSendOptions is the whole override rule, a per-request value wins, an absent one
	// inherits the global.
	settings, err := s.Deps.Repos.Settings.GetAll()
	if err != nil {
		return httpclient.Response{}, ipcerr.InternalErr(err)
	}
	opts := resolveSendOptions(settings.Api, args.Options, args.Incognito)

	tabID := args.TabID
	spec := adapterhost.OpSpec{ConnectionID: nil, Kind: "http", OpID: args.OpID, TabID: &tabID, Incognito: args.Incognito}

	_, value, err := s.Deps.Router.Host().RunOp(ctx, spec,
		func(runCtx context.Context, op *adapters.OpCtx) (any, error) {
			// op.SetCommand is called with the *unresolved* URL, both times — op_log. command is
			// a persisted SQLite column rendered in the Operations panel, and a {{token}} in a URL
			// is exactly the kind of thing a user puts a credential in. Resolving secrets before
			// this line would write a plaintext credential into kira.sqlite on every send.
			op.SetCommand(fmt.Sprintf("%s %s", args.Method, args.URL))

			// Stage 2: secrets enter here and go no further — resolved.URL/Headers/Body are
			// handed straight to httpclient.Send and never fed back into anything logged.
			url, headers, body, usedSecrets, resolveErr := s.Deps.ApiVars.ResolveRequest(
				args.URL, args.Headers, args.Body, args.CollectionID, args.EnvironmentID,
			)
			if resolveErr != nil {
				return nil, resolveErr
			}

			// opts is built before usedSecrets is known, so the per-send copy carries the replacer wire.go
			// needs to mask a body before truncating (a secret straddling the cut would otherwise leak a
			// prefix). nil means nothing to mask.
			sendOpts := opts
			sendOpts.WireMask = apivars.Replacer(usedSecrets)
			resp, sendErr := httpclient.Send(runCtx, httpclient.Request{
				Method:  args.Method,
				URL:     url,
				Headers: headers,
				Body:    body,
			}, sendOpts)
			if sendErr != nil {
				// The message can embed the resolved URL; mapHttpError runs outside this closure, past
				// where usedSecrets goes out of scope, so mask here.
				maskSendErr(sendErr, usedSecrets)
				return nil, sendErr
			}
			op.SetCommand(fmt.Sprintf("%s %s → %d %s", args.Method, args.URL, resp.Status, resp.StatusText))

			// Rendered exchange, Redirects and FinalURL come from the resolved request and carry plaintext
			// secrets. Mask here, where values are known: a secret must reach no copyable surface ungated
			// and no kira.sqlite column outside api_variables.secret_value.
			maskSecrets(&resp, usedSecrets)

			// Recorded from args, never from resolved. Best-effort: a failed insert logs and the
			// send still returns its response — a history feature must never be the reason a user
			// loses the answer they were waiting for.
			if !args.Incognito {
				if err := s.Deps.Repos.ResponseHistory.Record(model.ResponseHistoryRecord{
					ItemID:        args.ItemID,
					TabID:         args.TabID,
					EnvironmentID: args.EnvironmentID,
					Method:        args.Method,
					URL:           args.URL,
					Headers:       args.Headers,
					Body:          args.Body,
					Response:      resp,
				}); err != nil {
					slog.Warn("recording response history failed", "scope", "bridge/http", "opId", args.OpID, "err", err)
				}
			}

			return resp, nil
		})
	if err != nil {
		return httpclient.Response{}, mapHttpError(err)
	}
	resp, _ := value.(httpclient.Response)
	return resp, nil
}

// resolveSendOptions is P90's whole override rule: a per-request value wins, an absent one inherits
// the global.
func resolveSendOptions(g model.ApiSettings, o httpclient.Options, incognito bool) httpclient.Options {
	out := httpclient.Options{
		HTTPVersion:      orGlobal(o.HTTPVersion, g.HTTPVersion),
		RequestTimeoutMs: orGlobal(o.RequestTimeoutMs, g.RequestTimeoutMs),
		MaxResponseMb:    orGlobal(o.MaxResponseMb, g.MaxResponseMb),
		SSLVerify:        orGlobal(o.SSLVerify, g.SSLVerify),
		FollowRedirects:  orGlobal(o.FollowRedirects, g.FollowRedirects),
		MaxRedirects:     orGlobal(o.MaxRedirects, g.MaxRedirects),
		DisableCookieJar: orGlobal(o.DisableCookieJar, g.DisableCookieJar),
	}
	out.Ephemeral = incognito
	return out
}

func orGlobal[T any](override *T, global T) *T {
	if override != nil {
		return override
	}
	return &global
}

// ClearCookies is a thin bound method, no RunOp: it touches no connection and does no network I/O.
func (s *HttpService) ClearCookies() error {
	httpclient.ClearJar()
	return nil
}

// maskSecrets masks the wire exchange, response headers, redirect and final URLs:
// resolved URLs reach kira.sqlite, so masking happens here, at the point the values are already
// known, rather than inventing a second reveal gate. A no-op when no secret was substituted.
func maskSecrets(resp *httpclient.Response, used []apivars.UsedSecret) {
	replacer := apivars.Replacer(used)
	if replacer == nil {
		return
	}
	if resp.Wire != nil {
		// Options.WireMask already masked the body before truncation; this second pass covers the uncapped
		// request head from httputil.DumpRequestOut. Idempotent over the body.
		resp.Wire.Request = replacer.Replace(resp.Wire.Request)
		// The reasoning ("a Location header is a URL too — the most likely place for a
		// secret-bearing query string to reappear on a redirect") applies identically here:
		// ResponseHead renders the final hop's own header list.
		resp.Wire.ResponseHead = replacer.Replace(resp.Wire.ResponseHead)
		resp.Wire.MaskedSecrets = apivars.DistinctNames(used)
	}
	for i := range resp.Headers {
		resp.Headers[i].Value = replacer.Replace(resp.Headers[i].Value)
	}
	for i := range resp.Redirects {
		resp.Redirects[i].URL = replacer.Replace(resp.Redirects[i].URL)
	}
	resp.FinalURL = replacer.Replace(resp.FinalURL)
}

// maskSendErr masks herr.Message: classifySendErr's transport-error path (err.Error() wraps the
// dialed, i.e. resolved, URL) and resolveURL's bad-URL-parse-error path can embed the resolved URL
// straight into the message net/http or url.Parse produced — exactly the message RunOp's own
// err.Error() persists verbatim to op_log.error (host.go).
func maskSendErr(err error, used []apivars.UsedSecret) {
	var herr *httpclient.Error
	if !errors.As(err, &herr) {
		return
	}
	replacer := apivars.Replacer(used)
	if replacer == nil {
		return
	}
	herr.Message = replacer.Replace(herr.Message)
}

// mapHttpError joins httpclient's own four-code vocabulary into the ipcerr family — not
// adapters.ErrorCode, whose CodeConnect/CodeEngineDown views/shared/viewOp.ts's
// DISCONNECTED_CODES would misread as "the database connection is gone" and pop a Reconnect gate
// over a tab that has no connection to reconnect.
func mapHttpError(err error) error {
	var herr *httpclient.Error
	if errors.As(err, &herr) {
		return ipcerr.New(string(herr.Code), herr.Message)
	}
	return ipcerr.Wrap(err)
}
