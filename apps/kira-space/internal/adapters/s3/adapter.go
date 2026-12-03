package s3

import (
	"context"

	awss3 "github.com/aws/aws-sdk-go-v2/service/s3"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/page"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

func init() {
	adapters.Register("s3", func(deps adapters.Deps) (adapters.Adapter, error) {
		return &Adapter{deps: deps}, nil
	})
}

// connState is every field Connect/Disconnect write concurrently with an in-flight op reading them,
// guarded together via adapters.Guarded.
type connState struct {
	client *awss3.Client
	// scopedBucket (options.bucket) — set, this scopes the whole tree to one bucket, for
	// credentials that can only ever see that one bucket.
	scopedBucket string
	readOnly     bool
}

// Adapter: only the bucket is a project-tree row; prefix and object are reachable through the Browse tab
// via Children.
type Adapter struct {
	deps adapters.Deps

	state adapters.Guarded[connState]
}

// setConnected writes, under lock, every field a successful connect fills in.
func (a *Adapter) setConnected(client *awss3.Client, scopedBucket string, readOnly bool) {
	a.state.Update(func(s *connState) {
		s.client = client
		s.scopedBucket = scopedBucket
		s.readOnly = readOnly
	})
}

// clearConnected clears the connected fields under lock.
func (a *Adapter) clearConnected() {
	a.state.Update(func(s *connState) {
		s.client = nil
		s.scopedBucket = ""
	})
}

func (a *Adapter) Kind() string        { return "s3" }
func (a *Adapter) Caps() adapters.Caps { return caps }

// Connect opens the connection and probes it.
func (a *Adapter) Connect(ctx context.Context, cfg model.ResolvedConnectionConfig, op *adapters.OpCtx) (adapters.ConnectInfo, error) {
	client, err := connect(ctx, cfg, a.deps.Log)
	if err != nil {
		return adapters.ConnectInfo{}, err
	}
	scopedBucket := ""
	if raw, ok := cfg.Options["bucket"]; ok {
		if s, ok := raw.(string); ok && s != "" {
			scopedBucket = s
		}
	}
	if _, err := listBuckets(ctx, client, scopedBucket); err != nil {
		return adapters.ConnectInfo{}, err
	}
	a.setConnected(client, scopedBucket, cfg.ReadOnly)
	return adapters.ConnectInfo{ServerVersion: "Amazon S3"}, nil
}

// Disconnect closes the connection.
func (a *Adapter) Disconnect(ctx context.Context) error {
	a.clearConnected()
	return nil
}

// enforceScope refuses any bucket other than options.bucket: the tree honours the option, so
// crafted paths (an MCP agent's describe) must too.
func enforceScope(scopedBucket, bucket string) error {
	if scopedBucket != "" && bucket != scopedBucket {
		return adapters.New(adapters.CodeNotFound, "bucket not found: "+bucket, nil)
	}
	return nil
}

func (a *Adapter) requireClient() (*awss3.Client, error) {
	return adapters.RequireConnected(a.state.Load().client)
}

// Children lists one tree level.
func (a *Adapter) Children(ctx context.Context, path model.NodePath, op *adapters.OpCtx) (adapters.TreeChildren, error) {
	client, err := a.requireClient()
	if err != nil {
		return adapters.TreeChildren{}, err
	}
	segments := path.Segments
	if len(segments) == 0 {
		nodes, err := listBuckets(ctx, client, a.state.Load().scopedBucket)
		if err != nil {
			return adapters.TreeChildren{}, err
		}
		return adapters.TreeChildren{Nodes: nodes}, nil
	}

	bucketSegment := segments[0]
	if bucketSegment.Kind != "bucket" {
		return adapters.TreeChildren{}, adapters.UnexpectedPathKind(0, bucketSegment.Kind)
	}
	if err := enforceScope(a.state.Load().scopedBucket, bucketSegment.Name); err != nil {
		return adapters.TreeChildren{}, err
	}
	rest := segments[1:]
	// Children returns [] for a leaf, never an error: an 'object' node never has children.
	if len(rest) > 0 && rest[len(rest)-1].Kind == "object" {
		return adapters.TreeChildren{Nodes: []model.TreeNode{}}, nil
	}

	prefixSegments := make([]string, 0, len(rest))
	for _, seg := range rest {
		if seg.Kind != "prefix" {
			return adapters.TreeChildren{}, adapters.New(adapters.CodeNotFound, "unexpected path segment kind: "+seg.Kind, nil)
		}
		prefixSegments = append(prefixSegments, seg.Name)
	}
	return listPrefixChildren(ctx, client, bucketSegment.Name, prefixSegments, op)
}

// Describe is unreachable: caps.Describe is false.
func (a *Adapter) Describe(ctx context.Context, path model.NodePath, op *adapters.OpCtx) (model.ObjectMeta, error) {
	return model.ObjectMeta{}, adapters.Unsupported("s3", "describe")
}

// Definition is unreachable: caps.Definition is false.
func (a *Adapter) Definition(ctx context.Context, path model.NodePath, op *adapters.OpCtx) (model.ObjectDefinition, error) {
	return model.ObjectDefinition{}, adapters.Unsupported("s3", "definition")
}

// SchemaColumns — caps.SchemaColumns is false; unreachable. An S3 object has no column-shaped
// schema at all.
func (a *Adapter) SchemaColumns(ctx context.Context, path model.NodePath, op *adapters.OpCtx) ([]model.RelationColumns, error) {
	return nil, adapters.Unsupported("s3", "schemaColumns")
}

func (a *Adapter) resolveObjectTarget(path model.NodePath) (bucket, key string, err error) {
	segments := path.Segments
	if len(segments) == 0 {
		return "", "", adapters.New(adapters.CodeNotFound, "read requires a bucket/.../object path, got: "+model.EncodePath(segments), nil)
	}
	bucketSegment := segments[0]
	rest := segments[1:]
	if len(rest) == 0 {
		return "", "", adapters.New(adapters.CodeNotFound, "read requires a bucket/.../object path, got: "+model.EncodePath(segments), nil)
	}
	objectSegment := rest[len(rest)-1]
	if bucketSegment.Kind != "bucket" || objectSegment.Kind != "object" {
		return "", "", adapters.New(adapters.CodeNotFound, "read requires a bucket/.../object path, got: "+model.EncodePath(segments), nil)
	}
	if err := enforceScope(a.state.Load().scopedBucket, bucketSegment.Name); err != nil {
		return "", "", err
	}
	// objectSegment.Name is already the full key (catalog.go encodes it that way) — no
	// prefix-segment joining needed.
	return bucketSegment.Name, objectSegment.Name, nil
}

// Read returns one page of rows.
func (a *Adapter) Read(ctx context.Context, req adapters.ReadRequest, op *adapters.OpCtx) (page.Page, error) {
	if err := adapters.RejectConditions("s3", req.Conditions); err != nil {
		return nil, err
	}
	client, err := a.requireClient()
	if err != nil {
		return nil, err
	}
	bucket, key, err := a.resolveObjectTarget(req.Path)
	if err != nil {
		return nil, err
	}
	return readObject(ctx, client, bucket, key, op)
}

// Count returns a row count.
func (a *Adapter) Count(ctx context.Context, req adapters.CountRequest, op *adapters.OpCtx) (adapters.CountResult, error) {
	if err := adapters.RejectConditions("s3", req.Conditions); err != nil {
		return adapters.CountResult{}, err
	}
	client, err := a.requireClient()
	if err != nil {
		return adapters.CountResult{}, err
	}
	bucket, key, err := a.resolveObjectTarget(req.Path)
	if err != nil {
		return adapters.CountResult{}, err
	}
	return countObject(ctx, client, bucket, key, op)
}

// Preview renders the mutation without executing.
func (a *Adapter) Preview(plan model.MutationPlan) ([]string, error) {
	return preview(plan)
}

// Mutate: one client serves the bucket-rooted tree; mutate.go's resolveBucketSegment validates plan.Path.
func (a *Adapter) Mutate(ctx context.Context, plan model.MutationPlan, op *adapters.OpCtx) (model.MutationResult, error) {
	client, err := a.requireClient()
	if err != nil {
		return model.MutationResult{}, err
	}
	st := a.state.Load()
	return mutate(ctx, client, op, st.readOnly, st.scopedBucket, plan, a.deps.Log)
}

// Execute is never reached: caps.SQL is false.
func (a *Adapter) Execute(ctx context.Context, req model.ConsoleRequest, op *adapters.OpCtx) ([]page.Page, error) {
	return nil, adapters.NoQueryConsole("s3")
}

// DownloadObject forwards to transfer.go without AssertWritable: a download is a read.
func (a *Adapter) DownloadObject(ctx context.Context, req model.ObjectDownloadRequest, op *adapters.OpCtx) (model.ObjectTransferResult, error) {
	client, err := a.requireClient()
	if err != nil {
		return model.ObjectTransferResult{}, err
	}
	bucket, key, err := a.resolveObjectTarget(req.Path)
	if err != nil {
		return model.ObjectTransferResult{}, err
	}
	return downloadObject(ctx, client, bucket, key, req.DestPath, op)
}

// KeyTypes is unreachable: caps.KeyTypes is false, and an S3 object has no per-item type.
func (a *Adapter) KeyTypes(ctx context.Context, paths []model.NodePath, op *adapters.OpCtx) ([]string, error) {
	return nil, adapters.Unsupported("s3", "key types")
}

// Cancel is a no-op: no server-side kill exists, so the op ctx on every SDK call is the whole mechanism,
// and it also orders DownloadObject's temp-file cleanup.
func (a *Adapter) Cancel(ctx context.Context, opID string) (bool, error) {
	return false, nil
}
