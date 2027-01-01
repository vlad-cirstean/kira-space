package bridge

import (
	"context"
	"errors"
	"fmt"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/blockcore"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"log/slog"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapterhost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/environments"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/httpclient"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// HttpService runs one outbound HTTP request through the DB adapters' op scheduler.
type HttpService struct {
	Deps blockcore.Deps
}

// HttpSendArgs adds op-log addressing to httpclient.Request; TabID lets the Operations panel find a
// tab for a connectionless op.
type HttpSendArgs struct {
	OpID          string              `json:"opId"`
	TabID         string              `json:"tabId"`
	Method        string              `json:"method"`
	URL           string              `json:"url"`
	Headers       []httpclient.Header `json:"headers"`
	Body          httpclient.Body     `json:"body"`
	CollectionID  string              `json:"collectionId"`
	EnvironmentID string              `json:"environmentId"`
	// ItemID is the saved request this tab is bound to, "" for a scratch tab; it scopes the
	// response-history entry.
	ItemID string `json:"itemId"`
	// Incognito suppresses response history; false by default.
	Incognito bool `json:"incognito"`
	// Options holds per-request overrides; nil fields inherit the global default.
	Options httpclient.Options `json:"options"`
}

// Send runs through Host.RunOp with a nil ConnectionID. The dispatcher supplies ctx, so closing the
// window aborts it.
func (s *HttpService) Send(ctx context.Context, args HttpSendArgs) (httpclient.Response, error) {
	if args.OpID == "" {
		return httpclient.Response{}, ipcerr.Required("opId")
	}
	if args.TabID == "" {
		return httpclient.Response{}, ipcerr.Required("tabId")
	}

	settings, err := s.Deps.Out.Settings.Get(context.Background(), door.Empty{})
	if err != nil {
		return httpclient.Response{}, ipcerr.InternalErr(err)
	}
	opts := resolveSendOptions(model.ApiSettings(settings.Api), args.Options, args.Incognito)

	tabID := args.TabID
	spec := adapterhost.OpSpec{ConnectionID: nil, Kind: "http", OpID: args.OpID, TabID: &tabID, Incognito: args.Incognito}

	_, value, err := s.Deps.Router.Host().RunOp(ctx, spec,
		func(runCtx context.Context, op *adapters.OpCtx) (any, error) {
			// op.SetCommand takes the UNRESOLVED URL: op_log.command persists, and users put
			// credentials in {{token}}.
			op.SetCommand(fmt.Sprintf("%s %s", args.Method, args.URL))

			// Stage 2: secrets enter here and never feed anything logged.
			url, headers, body, usedSecrets, resolveErr := s.Deps.Environments.ResolveRequest(
				args.URL, args.Headers, args.Body, args.CollectionID, args.EnvironmentID,
			)
			if resolveErr != nil {
				return nil, resolveErr
			}

			// opts is built before usedSecrets is known, so it carries the replacer that masks a
			// body before truncating.
			sendOpts := opts
			sendOpts.WireMask = environments.Replacer(usedSecrets)
			resp, sendErr := httpclient.Send(runCtx, httpclient.Request{
				Method:  args.Method,
				URL:     url,
				Headers: headers,
				Body:    body,
			}, sendOpts)
			if sendErr != nil {
				// The message can embed the resolved URL; mapHttpError runs outside this closure,
				// so mask here.
				maskSendErr(sendErr, usedSecrets)
				return nil, sendErr
			}
			op.SetCommand(fmt.Sprintf("%s %s → %d %s", args.Method, args.URL, resp.Status, resp.StatusText))

			// Rendered exchange, Redirects and FinalURL carry plaintext secrets: mask here, where
			// the values are known.
			maskSecrets(&resp, usedSecrets)

			// Recorded from args, never resolved; a failed insert logs and the send still returns.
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

// resolveSendOptions: a per-request value wins, an absent one inherits the global.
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

// ClearCookies touches no connection and does no network I/O, so no RunOp.
func (s *HttpService) ClearCookies() error {
	httpclient.ClearJar()
	return nil
}

// maskSecrets masks the exchange, response headers, redirect and final URLs; no-op when no secret
// was substituted.
func maskSecrets(resp *httpclient.Response, used []environments.UsedSecret) {
	replacer := environments.Replacer(used)
	if replacer == nil {
		return
	}
	if resp.Wire != nil {
		// Options.WireMask masked the body already; this pass covers the uncapped request head.
		// Idempotent.
		resp.Wire.Request = replacer.Replace(resp.Wire.Request)
		// A Location header is a URL too, a likely home for a secret query string.
		resp.Wire.ResponseHead = replacer.Replace(resp.Wire.ResponseHead)
		resp.Wire.MaskedSecrets = environments.DistinctNames(used)
	}
	for i := range resp.Headers {
		resp.Headers[i].Value = replacer.Replace(resp.Headers[i].Value)
	}
	for i := range resp.Redirects {
		resp.Redirects[i].URL = replacer.Replace(resp.Redirects[i].URL)
	}
	resp.FinalURL = replacer.Replace(resp.FinalURL)
}

// maskSendErr masks herr.Message: transport and URL parse errors embed the resolved URL, and RunOp
// persists it.
func maskSendErr(err error, used []environments.UsedSecret) {
	var herr *httpclient.Error
	if !errors.As(err, &herr) {
		return
	}
	replacer := environments.Replacer(used)
	if replacer == nil {
		return
	}
	herr.Message = replacer.Replace(herr.Message)
}

// mapHttpError joins httpclient's codes into the ipcerr family, not adapters.ErrorCode, which would
// pop a Reconnect gate for CodeConnect.
func mapHttpError(err error) error {
	var herr *httpclient.Error
	if errors.As(err, &herr) {
		return ipcerr.New(string(herr.Code), herr.Message)
	}
	return ipcerr.Wrap(err)
}
