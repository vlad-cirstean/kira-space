package bridge

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/blockcore"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"log/slog"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapterhost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/environments"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/grpcclient"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/appevent"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// GrpcService is the bound schema discovery and call service, run through HttpService's op
// scheduler.
type GrpcService struct {
	Deps blockcore.Deps
}

// GrpcDescribeArgs names a descriptor source plus the scope stage 2 resolves against: collectionID
// and environmentID, either maybe empty (scratch tab).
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
	// OpID is optional; when set, Describe is a cancellable, unpersisted op.
	OpID string `json:"opId"`
}

func validDescriptorMode(mode string) bool {
	return mode == string(grpcclient.SourceReflection) || mode == string(grpcclient.SourceProto)
}

// resolveGrpcSource is Describe's stage 2: target and metadata substitute; protoPath, importPaths
// and caFile never do. used accumulates for one masking replacer.
func (s *GrpcService) resolveGrpcSource(args GrpcDescribeArgs, used *[]environments.UsedSecret) (grpcclient.Source, error) {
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
	resolver, err := s.Deps.Environments.NewResolver(args.CollectionID, args.EnvironmentID)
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

func grpcHasAnyReference(target string, metadata []grpcclient.MetaPair, message string) bool {
	if len(environments.Names(target)) > 0 {
		return true
	}
	for _, m := range metadata {
		if len(environments.Names(m.Name)) > 0 || len(environments.Names(m.Value)) > 0 {
			return true
		}
	}
	return len(environments.Names(message)) > 0
}

func resolveMetaPairs(resolver *environments.Resolver, pairs []grpcclient.MetaPair) []grpcclient.MetaPair {
	out := make([]grpcclient.MetaPair, len(pairs))
	for i, m := range pairs {
		out[i] = grpcclient.MetaPair{Name: resolver.Text(m.Name), Value: resolver.Text(m.Value)}
	}
	return out
}

// resolveGrpcCallSource is Call's stage 2: target and metadata always resolve, whatever the
// descriptor mode, with the same Resolver as the request message.
func (s *GrpcService) resolveGrpcCallSource(args GrpcCallArgs) (grpcclient.Source, string, []environments.UsedSecret, error) {
	src := grpcclient.Source{
		Mode: grpcclient.SourceMode(args.DescriptorMode), Target: args.Target, TLS: args.TLS,
		Metadata: args.Metadata, ProtoPath: args.ProtoPath, ImportPaths: args.ImportPaths,
	}
	var used []environments.UsedSecret
	if !grpcHasAnyReference(args.Target, args.Metadata, args.MessageJSON) {
		return src, args.MessageJSON, used, nil
	}
	resolver, err := s.Deps.Environments.NewResolver(args.CollectionID, args.EnvironmentID)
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
	used = make([]environments.UsedSecret, 0, len(resolver.Used()))
	used = append(used, resolver.Used()...)
	return src, resolvedMessage, used, nil
}

// Describe resolves services and methods; reflection metadata resolves through the same Resolver,
// is never persisted, and records no history row.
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

	var used []environments.UsedSecret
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

// GrpcCallArgs carries HttpSendArgs' op-log addressing plus call fields; WindowKey aims streamed
// batches at the opening window.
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
	// Incognito mirrors HttpSendArgs: skips recordGrpcHistory and, via the op spec, the op log.
	Incognito bool `json:"incognito"`
	// TimeoutMs bounds a unary call, clamped 0..3_600_000; absent inherits api.requestTimeoutMs; 0
	// is no deadline (the 5 s dial bound stays).
	TimeoutMs int `json:"timeoutMs,omitempty"`
}

// Call mirrors HttpService.Send: op.SetCommand gets the UNRESOLVED target and method before and
// after.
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
		settings, err := s.Deps.Out.Settings.Get(context.Background(), door.Empty{})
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
			// op_log.command is persisted and shown in the Operations panel: neither target nor
			// metadata (a {{secret}}-shaped authorization) may reach it resolved.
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
				// runServerStream masks its terminal error before emitting; masking after is too
				// late for that event.
				result, callErr = s.runServerStream(runCtx, args, callReq, used)
			} else {
				result, callErr = grpcclient.Unary(runCtx, callReq)
				if callErr != nil {
					maskGrpcError(callErr, used)
				} else {
					// A successful call's Header, Trailer and StatusMessage can echo a secret like
					// an error: mask before the renderer or recordGrpcHistory sees them.
					maskGrpcResult(&result, used)
				}
			}
			if callErr != nil {
				// A completed call includes a cancel or failure that received messages; no Partial
				// means no terminal outcome, so nothing records.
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

// recordGrpcHistory records unresolved args (secrets still {{name}}), best-effort, completed calls
// only: unary here, streaming before the terminal event.
func (s *GrpcService) recordGrpcHistory(args GrpcCallArgs, result grpcclient.CallResult) {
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

const (
	grpcCoalesceInterval = 60 * time.Millisecond
	grpcCoalesceMaxBatch = 64
	// grpcCoalesceMaxBytes bounds a batch's JSON so large messages (up to 16 MiB) flush singly, not
	// 64 per event.
	grpcCoalesceMaxBytes = 4 << 20
)

// GrpcCallEvent is ChannelGrpcCall's coalesced batch of streamed messages; seq is the first message
// index; status and error only on the terminal event.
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

// grpcCoalescer wraps appevent.Coalescer, flushing on 60 ms, 64 messages or a terminal event
// (always flushed, even empty, so the renderer sees done:true).
type grpcCoalescer struct {
	emit      appevent.Emitter
	windowKey string
	callID    string
	nextSeq   int
	gen       *appevent.Coalescer[grpcclient.Message, grpcCoalescerFinal]
}

func grpcMessageWeight(m grpcclient.Message) int {
	return max(len(m.JSON), grpcCoalesceMaxBytes/grpcCoalesceMaxBatch)
}

func newGrpcCoalescer(emit appevent.Emitter, windowKey, callID string) *grpcCoalescer {
	c := &grpcCoalescer{emit: emit, windowKey: windowKey, callID: callID}
	c.gen = appevent.NewCoalescer(grpcCoalesceInterval, grpcCoalesceMaxBytes, grpcMessageWeight, c.flush)
	return c
}

func (c *grpcCoalescer) push(m grpcclient.Message) { c.gen.Push(m) }

func (c *grpcCoalescer) finish(status *grpcclient.CallResult, errInfo *GrpcCallEventErr) {
	c.gen.Finish(grpcCoalescerFinal{status: status, errInfo: errInfo})
}

// flush runs under the Coalescer's lock, the sole mutator of nextSeq, so it needs none.
func (c *grpcCoalescer) flush(msgs []grpcclient.Message, done bool, final grpcCoalescerFinal) {
	seq := c.nextSeq
	c.nextSeq += len(msgs)
	c.emit.EmitTo(c.windowKey, ChannelGrpcCall, GrpcCallEvent{
		CallID: c.callID, Seq: seq, Messages: msgs, Done: done, Status: final.status, Error: final.errInfo,
	})
}

var serverStreamFn = grpcclient.ServerStream

// runServerStream holds one op for the stream's life and returns the terminal CallResult; history
// records before finish so a woken renderer finds the row.
func (s *GrpcService) runServerStream(ctx context.Context, args GrpcCallArgs, req grpcclient.CallRequest, used []environments.UsedSecret) (grpcclient.CallResult, error) {
	coalescer := newGrpcCoalescer(s.Deps.Out.Events, args.WindowKey, args.OpID)

	result, err := serverStreamFn(ctx, req, coalescer.push)
	if err != nil {
		maskGrpcError(err, used)
		var gerr *grpcclient.Error
		switch {
		case errors.As(err, &gerr) && gerr.Partial != nil:
			partial := *gerr.Partial
			// A cancel or failure that received messages is still a completed call: record before
			// the terminal event, which could race a History refetch.
			s.recordGrpcHistory(args, partial)
			coalescer.finish(&partial, &GrpcCallEventErr{Code: gerr.Code, Message: gerr.Message})
		case errors.As(err, &gerr):
			coalescer.finish(nil, &GrpcCallEventErr{Code: gerr.Code, Message: gerr.Message})
		default:
			coalescer.finish(nil, &GrpcCallEventErr{Code: grpcclient.CodeTransport, Message: err.Error()})
		}
		return grpcclient.CallResult{}, err
	}
	// Mask a successful stream's terminal Header, Trailer and StatusMessage before coalescer.finish
	// emits them.
	maskGrpcResult(&result, used)
	s.recordGrpcHistory(args, result)
	coalescer.finish(&result, nil)
	return result, nil
}

// maskGrpcError masks a *grpcclient.Error's Message (and a partial result's StatusMessage, Header,
// Trailer) back to {{name}} before mapGrpcError.
func maskGrpcError(err error, used []environments.UsedSecret) {
	var gerr *grpcclient.Error
	if !errors.As(err, &gerr) {
		return
	}
	replacer := environments.Replacer(used)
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

// maskGrpcResult is maskGrpcError for success: server-supplied fields can echo a substituted
// secret.
func maskGrpcResult(result *grpcclient.CallResult, used []environments.UsedSecret) {
	replacer := environments.Replacer(used)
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

// mapGrpcError joins grpcclient's four codes into ipcerr like mapHttpError; a Partial CallResult
// (failed or cancelled after messages) rides in Details.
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
