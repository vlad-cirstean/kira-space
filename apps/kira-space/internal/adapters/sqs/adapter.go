package sqs

import (
	"context"

	awssqs "github.com/aws/aws-sdk-go-v2/service/sqs"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/page"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

func init() {
	adapters.Register("sqs", func(deps adapters.Deps) (adapters.Adapter, error) {
		return &Adapter{deps: deps}, nil
	})
}

// connState holds fields Connect/Disconnect write while ops read; guarded via adapters.Guarded.
type connState struct {
	client   *awssqs.Client
	readOnly bool

	// queueURLs maps name to URL, saving a GetQueueUrl round trip per call.
	queueURLs map[string]string

	receiptHandles *receiptHandles
}

// Adapter is the SQS adapter; a queue is a stream-shaped leaf under a region.
type Adapter struct {
	deps adapters.Deps

	state adapters.Guarded[connState]
}

func (a *Adapter) Kind() string        { return "sqs" }
func (a *Adapter) Caps() adapters.Caps { return caps }

// Connect: the SDK client owns no sockets, so a failed listQueues probe just returns the mapped
// error.
func (a *Adapter) Connect(ctx context.Context, cfg model.ResolvedConnectionConfig, op *adapters.OpCtx) (adapters.ConnectInfo, error) {
	client, err := connect(ctx, cfg, a.deps.Log)
	if err != nil {
		return adapters.ConnectInfo{}, err
	}
	if _, err := listQueues(ctx, client); err != nil {
		return adapters.ConnectInfo{}, err
	}
	a.state.Update(func(s *connState) {
		s.client = client
		s.readOnly = cfg.ReadOnly
		s.queueURLs = map[string]string{}
		s.receiptHandles = newReceiptHandles()
	})
	return adapters.ConnectInfo{ServerVersion: "Amazon SQS"}, nil
}

// Disconnect clears both adapter-local caches under the lock.
func (a *Adapter) Disconnect(ctx context.Context) error {
	var handles *receiptHandles
	a.state.Update(func(s *connState) {
		s.client = nil
		s.queueURLs = nil
		handles = s.receiptHandles
		s.receiptHandles = nil
	})
	if handles != nil {
		handles.clear()
	}
	return nil
}

func (a *Adapter) requireClient() (*awssqs.Client, error) {
	return adapters.RequireConnected(a.state.Load().client)
}

// cacheQueueURL is a no-op after Disconnect nilled queueURLs: a nil-map write would panic.
func (a *Adapter) cacheQueueURL(name, url string) {
	a.state.Update(func(s *connState) {
		if s.queueURLs != nil {
			s.queueURLs[name] = url
		}
	})
}

func (a *Adapter) cachedQueueURL(name string) (string, bool) {
	// View, not Load: queueURLs mutates in place, so lookup shares the write's critical section.
	var url string
	var ok bool
	a.state.View(func(s connState) { url, ok = s.queueURLs[name] })
	return url, ok
}

func (a *Adapter) resolveQueueURLCached(ctx context.Context, client *awssqs.Client, name string) (string, error) {
	if url, ok := a.cachedQueueURL(name); ok {
		return url, nil
	}
	url, err := resolveQueueURL(ctx, client, name)
	if err != nil {
		return "", err
	}
	a.cacheQueueURL(name, url)
	return url, nil
}

// Children returns [] for a leaf, never an error: a queue node has no children.
func (a *Adapter) Children(ctx context.Context, path model.NodePath, op *adapters.OpCtx) (adapters.TreeChildren, error) {
	if len(path.Segments) > 0 {
		return adapters.TreeChildren{Nodes: []model.TreeNode{}}, nil
	}
	client, err := a.requireClient()
	if err != nil {
		return adapters.TreeChildren{}, err
	}
	listing, err := listQueues(ctx, client)
	if err != nil {
		return adapters.TreeChildren{}, err
	}
	for name, url := range listing.urlByName {
		a.cacheQueueURL(name, url)
	}
	return adapters.TreeChildren{Nodes: listing.nodes}, nil
}

// Describe is unreachable: caps.Describe is false.
func (a *Adapter) Describe(ctx context.Context, path model.NodePath, op *adapters.OpCtx) (model.ObjectMeta, error) {
	return model.ObjectMeta{}, adapters.Unsupported("sqs", "describe")
}

// SchemaColumns is unreachable: caps.SchemaColumns is false, and a queue has no column/PK/FK
// metadata.
func (a *Adapter) SchemaColumns(ctx context.Context, path model.NodePath, op *adapters.OpCtx) ([]model.RelationColumns, error) {
	return nil, adapters.Unsupported("sqs", "schemaColumns")
}

// resolveQueueTarget is the shared single-queue path check; its message text always says "read".
func (a *Adapter) resolveQueueTarget(path model.NodePath) (string, error) {
	segs, err := adapters.RequirePath(path, "read", adapters.Seg("queue"))
	if err != nil {
		return "", err
	}
	return segs[0].Name, nil
}

// Definition returns the object's definition.
func (a *Adapter) Definition(ctx context.Context, path model.NodePath, op *adapters.OpCtx) (model.ObjectDefinition, error) {
	client, err := a.requireClient()
	if err != nil {
		return model.ObjectDefinition{}, err
	}
	name, err := a.resolveQueueTarget(path)
	if err != nil {
		return model.ObjectDefinition{}, err
	}
	url, err := a.resolveQueueURLCached(ctx, client, name)
	if err != nil {
		return model.ObjectDefinition{}, err
	}
	return buildQueueDefinition(ctx, client, url, name)
}

// Read returns one page of rows.
func (a *Adapter) Read(ctx context.Context, req adapters.ReadRequest, op *adapters.OpCtx) (page.Page, error) {
	if err := adapters.RejectConditions("sqs", req.Conditions); err != nil {
		return nil, err
	}
	browseSeconds, err := parseStreamFilter(req.Filter)
	if err != nil {
		return nil, err
	}
	client, err := a.requireClient()
	if err != nil {
		return nil, err
	}
	name, err := a.resolveQueueTarget(req.Path)
	if err != nil {
		return nil, err
	}
	url, err := a.resolveQueueURLCached(ctx, client, name)
	if err != nil {
		return nil, err
	}
	return pollQueue(ctx, client, url, req, op, a.state.Load().receiptHandles, a.state.Load().readOnly, browseSeconds)
}

// Count returns a row count.
func (a *Adapter) Count(ctx context.Context, req adapters.CountRequest, op *adapters.OpCtx) (adapters.CountResult, error) {
	if err := adapters.RejectConditions("sqs", req.Conditions); err != nil {
		return adapters.CountResult{}, err
	}
	client, err := a.requireClient()
	if err != nil {
		return adapters.CountResult{}, err
	}
	name, err := a.resolveQueueTarget(req.Path)
	if err != nil {
		return adapters.CountResult{}, err
	}
	url, err := a.resolveQueueURLCached(ctx, client, name)
	if err != nil {
		return adapters.CountResult{}, err
	}
	return countQueue(ctx, client, url)
}

// Preview renders the mutation without executing.
func (a *Adapter) Preview(plan model.MutationPlan) ([]string, error) {
	name, err := a.resolveQueueTarget(plan.Path)
	if err != nil {
		return nil, err
	}
	return preview(plan, name)
}

// Mutate commits the plan.
func (a *Adapter) Mutate(ctx context.Context, plan model.MutationPlan, op *adapters.OpCtx) (model.MutationResult, error) {
	client, err := a.requireClient()
	if err != nil {
		return model.MutationResult{}, err
	}
	name, err := a.resolveQueueTarget(plan.Path)
	if err != nil {
		return model.MutationResult{}, err
	}
	url, err := a.resolveQueueURLCached(ctx, client, name)
	if err != nil {
		return model.MutationResult{}, err
	}
	return mutateQueue(ctx, client, url, name, a.state.Load().readOnly, plan, a.state.Load().receiptHandles, op)
}

// Execute is never reached: caps.SQL is false.
func (a *Adapter) Execute(ctx context.Context, req model.ConsoleRequest, op *adapters.OpCtx) ([]page.Page, error) {
	return nil, adapters.NoQueryConsole("sqs")
}

// DownloadObject is never reached: caps.FileTransfer is false.
func (a *Adapter) DownloadObject(ctx context.Context, req model.ObjectDownloadRequest, op *adapters.OpCtx) (model.ObjectTransferResult, error) {
	return model.ObjectTransferResult{}, adapters.Unsupported("sqs", "file transfer")
}

// KeyTypes is unreachable: caps.KeyTypes is false, and a queue's messages have no engine-level
// type.
func (a *Adapter) KeyTypes(ctx context.Context, paths []model.NodePath, op *adapters.OpCtx) ([]string, error) {
	return nil, adapters.Unsupported("sqs", "key types")
}

// Cancel is a permanent no-op: SQS has no server-side kill, so the op's ctx is the mechanism.
func (a *Adapter) Cancel(ctx context.Context, opID string) (bool, error) {
	return false, nil
}
