package bridge

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"log/slog"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapterhost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/apivars"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appcore"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/grpcclient"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/appevent"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// GrpcService is the bound service: schema discovery and a call, both run through the *existing* op
// scheduler HttpService already uses — no new scheduler, no new op log, no new cancel path.
type GrpcService struct {
	Deps appcore.Deps
}

// GrpcDescribeArgs names one descriptor source plus the scope stage 2 resolves the target and
// metadata against — collectionID/environmentID, both possibly empty (a scratch tab has no
// collection).
type GrpcDescribeArgs struct {
	DescriptorMode string                `json:"descriptorMode"`
	Target         string                `json:"target"`
	TLS            grpcclient.TLSConfig  `json:"tls"`
	Metadata       []grpcclient.MetaPair `json:"metadata"`
	ProtoPath      string                `json:"protoPath"`
	ImportPaths    []string              `json:"importPaths"`
	CollectionID   string                `json:"collectionId"`
	EnvironmentID  string                `json:"environmentId"`
	Reload         bool                  `json:"reload"`
	// OpID is optional; when set, Describe is a cancellable op (OpsService.Cancel), not persisted.
	OpID string `json:"opId"`
}

func validDescriptorMode(mode string) bool {
	return mode == string(grpcclient.SourceReflection) || mode == string(grpcclient.SourceProto)
}

// resolveGrpcSource is Describe's stage 2: target and metadata are substitutable; protoPath, importPaths
// and caFile are local paths, never substituted. A .proto source resolves nothing (no target needed); Call
// dials a real target and uses resolveGrpcCallSource. used accumulates into the caller's slice so one
// masking replacer covers a bridge method.
func (s *GrpcService) resolveGrpcSource(args GrpcDescribeArgs, used *[]apivars.UsedSecret) (grpcclient.Source, error) {
	src := grpcclient.Source{
		Mode: grpcclient.SourceMode(args.DescriptorMode), Target: args.Target, TLS: args.TLS,
		Metadata: args.Metadata, ProtoPath: args.ProtoPath, ImportPaths: args.ImportPaths,
	}
	if args.DescriptorMode != string(grpcclient.SourceReflection) {
		return src, nil
	}
	if !grpcHasAnyReference(args.Target, args.Metadata, "") {
		return src, nil
	}
	resolver, err := s.Deps.ApiVars.NewResolver(args.CollectionID, args.EnvironmentID)
	if err != nil {
		return grpcclient.Source{}, err
	}
	if !resolver.Any() {
		return src, nil
	}
	src.Target = resolver.Text(args.Target)
	src.Metadata = resolveMetaPairs(resolver, args.Metadata)
	if err := resolver.Err(); err != nil {
		return grpcclient.Source{}, err
	}
	*used = append(*used, resolver.Used()...)
	return src, nil
}

// grpcHasAnyReference mirrors apivars' own referencedFields short-circuit (resolve.go) for
// gRPC's own three substitutable fields — before ever querying a secret, is there anything to
// resolve at all.
func grpcHasAnyReference(target string, metadata []grpcclient.MetaPair, message string) bool {
	if len(apivars.Names(target)) > 0 {
		return true
	}
	for _, m := range metadata {
		if len(apivars.Names(m.Name)) > 0 || len(apivars.Names(m.Value)) > 0 {
			return true
		}
	}
	return len(apivars.Names(message)) > 0
}

func resolveMetaPairs(resolver *apivars.Resolver, pairs []grpcclient.MetaPair) []grpcclient.MetaPair {
	out := make([]grpcclient.MetaPair, len(pairs))
	for i, m := range pairs {
		out[i] = grpcclient.MetaPair{Name: resolver.Text(m.Name), Value: resolver.Text(m.Value)}
	}
	return out
}

// resolveGrpcCallSource is Call's stage 2: target and metadata always resolve, whatever the descriptor
// mode. It resolves the request message with the same Resolver instance.
func (s *GrpcService) resolveGrpcCallSource(args GrpcCallArgs) (grpcclient.Source, string, []apivars.UsedSecret, error) {
	src := grpcclient.Source{
		Mode: grpcclient.SourceMode(args.DescriptorMode), Target: args.Target, TLS: args.TLS,
		Metadata: args.Metadata, ProtoPath: args.ProtoPath, ImportPaths: args.ImportPaths,
	}
	var used []apivars.UsedSecret
	if !grpcHasAnyReference(args.Target, args.Metadata, args.MessageJSON) {
		return src, args.MessageJSON, used, nil
	}
	resolver, err := s.Deps.ApiVars.NewResolver(args.CollectionID, args.EnvironmentID)
	if err != nil {
		return grpcclient.Source{}, "", nil, err
	}
	if !resolver.Any() {
		return src, args.MessageJSON, used, nil
	}
	src.Target = resolver.Text(args.Target)
	src.Metadata = resolveMetaPairs(resolver, args.Metadata)
	resolvedMessage := resolver.Text(args.MessageJSON)
	if err := resolver.Err(); err != nil {
		return grpcclient.Source{}, "", nil, err
	}
	used = make([]apivars.UsedSecret, 0, len(resolver.Used()))
	used = append(used, resolver.Used()...)
	return src, resolvedMessage, used, nil
}

// Describe resolves a target's services and methods. /the reflection call's own metadata is
// resolved through the same Resolver, in this one bridge method, and never persisted — a Describe
// result records no history row.
func (s *GrpcService) Describe(ctx context.Context, args GrpcDescribeArgs) (grpcclient.Schema, error) {
	if !validDescriptorMode(args.DescriptorMode) {
		return grpcclient.Schema{}, ipcerr.Contract("descriptorMode must be 'reflection' or 'proto'")
	}
	if args.DescriptorMode == string(grpcclient.SourceReflection) && args.Target == "" {
		return grpcclient.Schema{}, ipcerr.Required("target")
	}
	if args.DescriptorMode == string(grpcclient.SourceProto) && args.ProtoPath == "" {
		return grpcclient.Schema{}, ipcerr.Required("protoPath")
	}

	var used []apivars.UsedSecret
	src, err := s.resolveGrpcSource(args, &used)
	if err != nil {
		return grpcclient.Schema{}, mapGrpcError(err)
	}
	if args.Reload {
		grpcclient.InvalidateCache(src)
	}

	var schema grpcclient.Schema
	if args.OpID == "" {
		schema, err = grpcclient.Describe(ctx, src)
	} else {
		// Cancellable, not RunOp: a describe is no operation worth a row in the Operations panel.
		runCtx, release, regErr := s.Deps.Router.Host().Cancellable(ctx, args.OpID)
		if regErr != nil {
			return grpcclient.Schema{}, mapGrpcError(regErr)
		}
		defer release()
		schema, err = grpcclient.Describe(runCtx, src)
	}
	if err != nil {
		maskGrpcError(err, used)
		return grpcclient.Schema{}, mapGrpcError(err)
	}
	return schema, nil
}

// GrpcCallArgs carries HttpSendArgs' own op-log addressing (OpID/TabID/CollectionID/
// EnvironmentID/ItemID) plus a gRPC call's own fields. EmitTo needs WindowKey to aim a streaming
// call's message batches at the one window that opened it, exactly as TabsService.List/Save and
// WindowsService.Ensure already carry it (control.ts:334-340).
type GrpcCallArgs struct {
	OpID           string                `json:"opId"`
	TabID          string                `json:"tabId"`
	WindowKey      string                `json:"windowKey"`
	Streaming      bool                  `json:"streaming"`
	DescriptorMode string                `json:"descriptorMode"`
	Target         string                `json:"target"`
	TLS            grpcclient.TLSConfig  `json:"tls"`
	ProtoPath      string                `json:"protoPath"`
	ImportPaths    []string              `json:"importPaths"`
	Service        string                `json:"service"`
	Method         string                `json:"method"`
	MessageJSON    string                `json:"messageJson"`
	Metadata       []grpcclient.MetaPair `json:"metadata"`
	CollectionID   string                `json:"collectionId"`
	EnvironmentID  string                `json:"environmentId"`
	ItemID         string                `json:"itemId"`
	// Incognito is: HttpSendArgs' own addition, mirrored here — suppresses recordGrpcHistory
	// below and rides along on the op spec so the op log skips persisting this op too
	// (adapterhost/host.go, oplog/wire.go).
	Incognito bool `json:"incognito"`
	// TimeoutMs bounds a unary call, clamped to 0..3_600_000; absent inherits api.requestTimeoutMs.
	// Zero means no deadline (the 5 s dial bound still applies).
	TimeoutMs int `json:"timeoutMs,omitempty"`
}

// Call is bridge/http.go's Send with a different payload, deliberately down to the ordering:
// op.SetCommand receives the UNRESOLVED target and method, both before and after the call — the
// same P5 rule HttpService.Send follows, verbatim.
func (s *GrpcService) Call(ctx context.Context, args GrpcCallArgs) (grpcclient.CallResult, error) {
	if args.OpID == "" {
		return grpcclient.CallResult{}, ipcerr.Required("opId")
	}
	if args.TabID == "" {
		return grpcclient.CallResult{}, ipcerr.Required("tabId")
	}
	if !validDescriptorMode(args.DescriptorMode) {
		return grpcclient.CallResult{}, ipcerr.Contract("descriptorMode must be 'reflection' or 'proto'")
	}
	if args.Service == "" || args.Method == "" {
		return grpcclient.CallResult{}, ipcerr.Contract("service and method are required")
	}

	timeoutMs := args.TimeoutMs
	if timeoutMs == 0 {
		settings, err := s.Deps.Repos.Settings.GetAll()
		if err != nil {
			return grpcclient.CallResult{}, ipcerr.InternalErr(err)
		}
		timeoutMs = settings.Api.RequestTimeoutMs
	}
	timeoutMs = min(max(timeoutMs, 0), 3_600_000)

	tabID := args.TabID
	spec := adapterhost.OpSpec{ConnectionID: nil, Kind: "grpc", OpID: args.OpID, TabID: &tabID, Incognito: args.Incognito}
	unresolvedMethod := args.Service + "/" + args.Method

	_, value, err := s.Deps.Router.Host().RunOp(ctx, spec,
		func(runCtx context.Context, op *adapters.OpCtx) (any, error) {
			// P5, applied to gRPC verbatim: op_log.command is a persisted SQLite column rendered in
			// the Operations panel, so both the target and the metadata a {{secret}}-shaped
			// authorization value might live in must never reach it resolved.
			op.SetCommand(fmt.Sprintf("%s → %s", unresolvedMethod, args.Target))

			src, resolvedMessage, used, resolveErr := s.resolveGrpcCallSource(args)
			if resolveErr != nil {
				return nil, resolveErr
			}

			callReq := grpcclient.CallRequest{
				Target: src.Target, TLS: args.TLS, Source: src,
				FullMethod:  "/" + args.Service + "/" + args.Method,
				MessageJSON: resolvedMessage, Metadata: src.Metadata,
				Timeout: time.Duration(timeoutMs) * time.Millisecond,
			}

			var result grpcclient.CallResult
			var callErr error
			if args.Streaming {
				// runServerStream masks its own terminal error before emitting it to the renderer
				// (push channel) — masking here too, after the fact, would be too late for that
				// already-emitted event.
				result, callErr = s.runServerStream(runCtx, args, callReq, used)
			} else {
				result, callErr = grpcclient.Unary(runCtx, callReq)
				if callErr != nil {
					maskGrpcError(callErr, used)
				} else {
					// A successful call's Header, Trailer and StatusMessage can echo a substituted secret
					// like an error's can; mask before the renderer or recordGrpcHistory (persists to
					// kira.db) sees it.
					maskGrpcResult(&result, used)
				}
			}
			if callErr != nil {
				// "a completed call" includes a cancellation or a failure that received messages
				// — the terminal status the caller sees either way. Only a call that never
				// produced any terminal outcome at all (no Partial) records nothing.
				var gerr *grpcclient.Error
				if errors.As(callErr, &gerr) && gerr.Partial != nil {
					op.SetCommand(fmt.Sprintf("%s → %s → %s", unresolvedMethod, args.Target, gerr.Partial.CodeName))
					if !args.Streaming {
						s.recordGrpcHistory(args, *gerr.Partial)
					}
				}
				return nil, callErr
			}

			op.SetCommand(fmt.Sprintf("%s → %s → %s", unresolvedMethod, args.Target, result.CodeName))

			if !args.Streaming {
				s.recordGrpcHistory(args, result)
			}

			return result, nil
		})
	if err != nil {
		return grpcclient.CallResult{}, mapGrpcError(err)
	}
	result, _ := value.(grpcclient.CallResult)
	return result, nil
}

// recordGrpcHistory records from unresolved args (secrets still {{name}}). Best-effort: a failed insert
// logs and the call returns. Only completed calls record; a cancellation with received messages counts.
// Unary records here, before the renderer's await resolves. Streaming records in runServerStream before the
// terminal event, since the renderer wakes on that event; Call skips streaming via `if !args.Streaming`.
func (s *GrpcService) recordGrpcHistory(args GrpcCallArgs, result grpcclient.CallResult) {
	// : one guard covers all four call sites (unary and streaming) — nothing about an incognito
	// call reaches SQLite.
	if args.Incognito {
		return
	}
	streaming := model.GrpcStreamingUnary
	if args.Streaming {
		streaming = model.GrpcStreamingServer
	}
	messages := make([]model.GrpcCallSnapshotMessage, len(result.Messages))
	for i, m := range result.Messages {
		messages[i] = model.GrpcCallSnapshotMessage{Seq: m.Seq, JSON: m.JSON, WireBytes: m.WireBytes, OffsetMs: m.OffsetMs}
	}
	if err := s.Deps.Repos.GrpcHistory.Record(model.GrpcCallHistoryRecord{
		ItemID: args.ItemID, TabID: args.TabID, EnvironmentID: args.EnvironmentID,
		Target: args.Target, Method: args.Service + "/" + args.Method, Streaming: streaming,
		Metadata: metaPairsToSavedRows(args.Metadata), Message: args.MessageJSON,
		Code: int(result.Code), CodeName: result.CodeName, StatusMessage: result.StatusMessage,
		ElapsedMs: int(result.ElapsedMs), MessageCount: result.MessageCount, MessageBytes: result.MessageBytes,
		Messages: messages,
		Header:   metaPairsToSavedRows(result.Header), Trailer: metaPairsToSavedRows(result.Trailer),
	}); err != nil {
		slog.Warn("recording grpc call history failed", "scope", "bridge/grpc", "opId", args.OpID, "err", err)
	}
}

func metaPairsToSavedRows(pairs []grpcclient.MetaPair) []model.SavedGrpcMetaRow {
	out := make([]model.SavedGrpcMetaRow, len(pairs))
	for i, p := range pairs {
		out[i] = model.SavedGrpcMetaRow{Name: p.Name, Value: p.Value, Enabled: true}
	}
	return out
}

// ---- the coalescing push channel ----

const (
	grpcCoalesceInterval = 60 * time.Millisecond
	grpcCoalesceMaxBatch = 64
	// grpcCoalesceMaxBytes bounds one batch's JSON so a stream of large messages (up to 16 MiB
	// each) flushes per message instead of piling 64 into one Wails event.
	grpcCoalesceMaxBytes = 4 << 20
)

// GrpcCallEvent is ChannelGrpcCall's own payload (packages/shared/domain/grpc.ts's GrpcCallEvent,
// field for field) — one coalesced batch of a server-streaming call's messages. seq is the index
// of the first message in the batch, so the renderer appends by index and a future reviewer can
// detect a gap; status/error are set only on the terminal event.
type GrpcCallEvent struct {
	CallID   string                 `json:"callId"`
	Seq      int                    `json:"seq"`
	Messages []grpcclient.Message   `json:"messages"`
	Done     bool                   `json:"done"`
	Status   *grpcclient.CallResult `json:"status,omitempty"`
	Error    *GrpcCallEventErr      `json:"error,omitempty"`
}

type GrpcCallEventErr struct {
	Code    string `json:"code"`
	Message string `json:"message"`
}

// grpcCoalescerFinal is the extra payload only the terminal flush carries.
type grpcCoalescerFinal struct {
	status  *grpcclient.CallResult
	errInfo *GrpcCallEventErr
}

// grpcCoalescer wraps appevent.Coalescer, flushing on 60 ms, 64 messages or a terminal event (always
// flushed, even empty, so the renderer sees done:true). It tracks nextSeq, which only this and
// searchCoalescer need.
type grpcCoalescer struct {
	emit      appcore.Emitter
	windowKey string
	callID    string
	nextSeq   int
	gen       *appevent.Coalescer[grpcclient.Message, grpcCoalescerFinal]
}

// grpcMessageWeight counts a message by its JSON size, floored so grpcCoalesceMaxBatch small
// messages still fill a batch.
func grpcMessageWeight(m grpcclient.Message) int {
	return max(len(m.JSON), grpcCoalesceMaxBytes/grpcCoalesceMaxBatch)
}

func newGrpcCoalescer(emit appcore.Emitter, windowKey, callID string) *grpcCoalescer {
	c := &grpcCoalescer{emit: emit, windowKey: windowKey, callID: callID}
	c.gen = appevent.NewCoalescer(grpcCoalesceInterval, grpcCoalesceMaxBytes, grpcMessageWeight, c.flush)
	return c
}

// push is grpcclient.ServerStream's onMessage callback — called synchronously from the one
// goroutine reading the stream, never concurrently with itself.
func (c *grpcCoalescer) push(m grpcclient.Message) { c.gen.Push(m) }

// finish is the terminal flush — always sent, even with nothing pending, so the renderer always
// learns the call ended.
func (c *grpcCoalescer) finish(status *grpcclient.CallResult, errInfo *GrpcCallEventErr) {
	c.gen.Finish(grpcCoalescerFinal{status: status, errInfo: errInfo})
}

// flush runs serialized under the generic Coalescer's own lock — the sole mutator of nextSeq, so
// no lock of its own is needed for it.
func (c *grpcCoalescer) flush(msgs []grpcclient.Message, done bool, final grpcCoalescerFinal) {
	seq := c.nextSeq
	c.nextSeq += len(msgs)
	c.emit.EmitTo(c.windowKey, ChannelGrpcCall, GrpcCallEvent{
		CallID: c.callID, Seq: seq, Messages: msgs, Done: done, Status: final.status, Error: final.errInfo,
	})
}

// serverStreamFn — grpcclient.ServerStream, the exact function runServerStream calls — is a
// package-level var rather than a direct call so a test can swap in a fake that returns a
// controlled CallResult/error with no real network round trip (httpclient/wire.go's own
// wireProxyFunc is this codebase's existing precedent for the same seam-by-var shape).
var serverStreamFn = grpcclient.ServerStream

// runServerStream holds one op for the stream's life, pushes messages through the coalescer and returns the
// terminal CallResult. History records before finish so a renderer woken by the terminal event finds the
// row; Call skips streaming to avoid a double insert.
func (s *GrpcService) runServerStream(ctx context.Context, args GrpcCallArgs, req grpcclient.CallRequest, used []apivars.UsedSecret) (grpcclient.CallResult, error) {
	coalescer := newGrpcCoalescer(s.Deps.Events, args.WindowKey, args.OpID)

	result, err := serverStreamFn(ctx, req, coalescer.push)
	if err != nil {
		maskGrpcError(err, used)
		var gerr *grpcclient.Error
		switch {
		case errors.As(err, &gerr) && gerr.Partial != nil:
			partial := *gerr.Partial
			// a cancellation or failure that received messages is still a completed call —
			// recorded here, before the terminal event that could race a History pane's own refetch
			// of this same row.
			s.recordGrpcHistory(args, partial)
			coalescer.finish(&partial, &GrpcCallEventErr{Code: gerr.Code, Message: gerr.Message})
		case errors.As(err, &gerr):
			coalescer.finish(nil, &GrpcCallEventErr{Code: gerr.Code, Message: gerr.Message})
		default:
			coalescer.finish(nil, &GrpcCallEventErr{Code: grpcclient.CodeTransport, Message: err.Error()})
		}
		return grpcclient.CallResult{}, err
	}
	// Same reasoning as Call's own unary success branch: a successful stream's terminal
	// Header/Trailer/StatusMessage must be masked before coalescer.finish emits it over the push
	// channel — after finish returns is too late, the same "too-late-to-mask-afterwards" problem
	// already identified for the error case.
	maskGrpcResult(&result, used)
	s.recordGrpcHistory(args, result)
	coalescer.finish(&result, nil)
	return result, nil
}

// ---- /masking and error mapping ----

// maskGrpcError masks a *grpcclient.Error's own Message (and, for a partial stream result, its
// StatusMessage/Header/Trailer values) back to {{name}} form before it ever reaches mapGrpcError
// — the same strings.Replacer shape apivars.Replacer builds, a second consumer of the one
// unexported helper this package already has.
func maskGrpcError(err error, used []apivars.UsedSecret) {
	var gerr *grpcclient.Error
	if !errors.As(err, &gerr) {
		return
	}
	replacer := apivars.Replacer(used)
	if replacer == nil {
		return
	}
	gerr.Message = replacer.Replace(gerr.Message)
	if gerr.Partial != nil {
		gerr.Partial.StatusMessage = replacer.Replace(gerr.Partial.StatusMessage)
		for i := range gerr.Partial.Header {
			gerr.Partial.Header[i].Value = replacer.Replace(gerr.Partial.Header[i].Value)
		}
		for i := range gerr.Partial.Trailer {
			gerr.Partial.Trailer[i].Value = replacer.Replace(gerr.Partial.Trailer[i].Value)
		}
	}
}

// maskGrpcResult is maskGrpcError for the success path: StatusMessage, Header and Trailer come from the
// server and can echo a substituted secret.
func maskGrpcResult(result *grpcclient.CallResult, used []apivars.UsedSecret) {
	replacer := apivars.Replacer(used)
	if replacer == nil {
		return
	}
	result.StatusMessage = replacer.Replace(result.StatusMessage)
	for i := range result.Header {
		result.Header[i].Value = replacer.Replace(result.Header[i].Value)
	}
	for i := range result.Trailer {
		result.Trailer[i].Value = replacer.Replace(result.Trailer[i].Value)
	}
}

// mapGrpcError joins grpcclient's own four-code vocabulary into the ipcerr family — mirrors
// mapHttpError (bridge/http.go): when the failure carries a Partial CallResult (a stream that
// delivered some messages before failing or being cancelled), it is marshalled into Details
// for a renderer that knows how to read it, the same channel mapHttpError already uses.
func mapGrpcError(err error) error {
	var gerr *grpcclient.Error
	if errors.As(err, &gerr) {
		e := ipcerr.New(gerr.Code, gerr.Message)
		if gerr.Partial != nil {
			if b, mErr := json.Marshal(gerr.Partial); mErr == nil {
				e.Details = b
			} else {
				slog.Warn("marshalling partial gRPC call result failed", "scope", "bridge/grpc", "err", mErr)
			}
		}
		return e
	}
	return ipcerr.Wrap(err)
}
