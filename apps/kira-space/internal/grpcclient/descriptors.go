package grpcclient

import (
	"bytes"
	"container/list"
	"context"
	"crypto/sha256"
	"encoding/hex"
	"encoding/json"
	"fmt"
	"strings"
	"sync"

	"golang.org/x/sync/singleflight"
	"google.golang.org/protobuf/encoding/protojson"
	"google.golang.org/protobuf/proto"
	"google.golang.org/protobuf/reflect/protodesc"
	"google.golang.org/protobuf/reflect/protoreflect"
	"google.golang.org/protobuf/reflect/protoregistry"
	"google.golang.org/protobuf/types/dynamicpb"
)

// SourceMode names one of the two descriptor sources.
type SourceMode string

const (
	SourceReflection SourceMode = "reflection"
	SourceProto      SourceMode = "proto"
)

// MetaPair is one gRPC metadata name/value pair; bridge/grpc.go passes it across the wire both ways, so it carries
// JSON tags directly, as HttpSendArgs reuses httpclient.Header.
type MetaPair struct {
	Name  string `json:"name"`
	Value string `json:"value"`
}

// TLSConfig is the dial-time TLS decision. InsecureSkipVerify is deliberately absent: verification is always on, with no per-request opt-out.
type TLSConfig struct {
	Enabled    bool   `json:"enabled"`
	CAFile     string `json:"caFile"`
	ServerName string `json:"serverName"`
}

// Source names one descriptor source — either a live server's reflection, or a supplied .proto file.
type Source struct {
	Mode SourceMode

	Target   string
	TLS      TLSConfig
	Metadata []MetaPair

	ProtoPath   string
	ImportPaths []string
}

// Schema is the projection the renderer browses, never a descriptor or registry: the renderer must not parse a wire protocol, and a full descriptor set is megabytes.
type Schema struct {
	Services []Service `json:"services"`
	Mode     string    `json:"mode"`
	Warnings []string  `json:"warnings"`
}

type Service struct {
	Name string `json:"name"` // short, for display
	// FullName is the package-qualified name a Call addresses.
	FullName string   `json:"fullName"`
	Methods  []Method `json:"methods"`
}

type Method struct {
	Name            string `json:"name"`
	FullName        string `json:"fullName"`
	ClientStreaming bool   `json:"clientStreaming"`
	ServerStreaming bool   `json:"serverStreaming"`
	InputType       string `json:"inputType"`
	OutputType      string `json:"outputType"`
	// RequestTemplate is the empty-instance JSON of the input message (EmitUnpopulated, Multiline) the editor seeds with.
	// Not recursive into nested messages (a self-referential one would not terminate): a nested message renders as {}.
	RequestTemplate string `json:"requestTemplate"`
}

// CallResult is the terminal outcome of a call: a non-OK gRPC status lives HERE, not in the returned error. MessageCount
// and MessageBytes are the true, uncapped totals regardless of len(Messages); elision checks compare against them.
type CallResult struct {
	Code          int32      `json:"code"`
	CodeName      string     `json:"codeName"`
	StatusMessage string     `json:"statusMessage"`
	ElapsedMs     int64      `json:"elapsedMs"`
	Header        []MetaPair `json:"header"`
	Trailer       []MetaPair `json:"trailer"`
	MessageCount  int        `json:"messageCount"`
	MessageBytes  int        `json:"messageBytes"`
	Messages      []Message  `json:"messages,omitempty"`
}

// Message is one message of a call: its wire size (approximated by the encoded length, as no stats.Handler is installed) and its arrival offset from the call start.
type Message struct {
	Seq       int    `json:"seq"`
	JSON      string `json:"json"`
	WireBytes int    `json:"wireBytes"`
	OffsetMs  int64  `json:"offsetMs"`
}

// resolved is one Source's linked descriptors, cached for the process. files is a private *protoregistry.Files, never
// GlobalFiles: a duplicate file path there panics, and two users' .proto files declaring one package is ordinary.
type resolved struct {
	files    *protoregistry.Files
	mode     string
	warnings []string
}

// maxCachedDescriptorBytes bounds descriptorCache by size on top of the entry count: a fixed count cannot adapt to one huge registry versus many small ones.
var maxCachedDescriptorBytes int64 = 64 * 1024 * 1024 // 64 MiB

// descriptorCache is keyed by a SHA-256 digest of the Source's fields, never the fields themselves, so a secret in them stays out
// of the map. Same shape as enginecache.ByteLru, not reused: its EntryMeta fits the DB query cache.
var descriptorCache = struct {
	mu         sync.Mutex
	byKey      map[string]*list.Element // Value is *descriptorCacheEntry
	order      *list.List               // front = least recently used, back = most recently used
	totalBytes int64
	// generation is the staleness guard, keyed like byKey, never pruned. InvalidateCache bumps it; resolveSource captures it first and
	// descriptorCachePut skips the Put if it moved, so a resolution in flight during Reload cannot restore stale descriptors.
	generation map[string]int64
}{byKey: map[string]*list.Element{}, order: list.New(), generation: map[string]int64{}}

// resolveGroup collapses concurrent resolveSource calls for one key into one resolution, so two Calls (or a Call racing a
// Describe) on the same uncached Source pay one reflection round trip or .proto parse.
var resolveGroup singleflight.Group

type descriptorCacheEntry struct {
	key   string
	r     *resolved
	bytes int64
}

// approxDescriptorBytes sums the encoded size of every file in files: cheap once per Put, never per Get. A nil files costs 0.
func approxDescriptorBytes(files *protoregistry.Files) int64 {
	var total int64
	files.RangeFiles(func(fd protoreflect.FileDescriptor) bool {
		total += int64(proto.Size(protodesc.ToFileDescriptorProto(fd)))
		return true
	})
	return total
}

// cacheKey excludes metadata values: a per-call dynamic value (e.g. {{$guid}} in an auth header) would mint a new key every call and defeat
// "a Call following a Describe costs no second round trip". Metadata names stay (a different tenant header is a different schema). The key is
// mode-aware: hashing reflection-only and proto-only fields both gave Describe and Call different keys for one proto Source, so Reload's InvalidateCache missed Call's entry.
func cacheKey(src Source) string {
	h := sha256.New()
	fmt.Fprintf(h, "%s\x00", src.Mode)
	switch src.Mode {
	case SourceProto:
		fmt.Fprintf(h, "%s\x00", src.ProtoPath)
		for _, p := range src.ImportPaths {
			fmt.Fprintf(h, "%s\x00", p)
		}
	default: // SourceReflection
		fmt.Fprintf(h, "%s\x00%t\x00%s\x00%s\x00", src.Target, src.TLS.Enabled, src.TLS.CAFile, src.TLS.ServerName)
		for _, m := range src.Metadata {
			fmt.Fprintf(h, "%s\x00", m.Name)
		}
	}
	return hex.EncodeToString(h.Sum(nil))
}

// descriptorCacheGet, Put and evictLocked assume the caller holds descriptorCache.mu.
func descriptorCacheGet(key string) (*resolved, bool) {
	descriptorCache.mu.Lock()
	defer descriptorCache.mu.Unlock()
	el, ok := descriptorCache.byKey[key]
	if !ok {
		return nil, false
	}
	descriptorCache.order.MoveToBack(el)
	return el.Value.(*descriptorCacheEntry).r, true
}

// descriptorCacheGeneration reads key's invalidation counter; resolveSource passes it back to descriptorCachePut, which stores only if it is unchanged.
func descriptorCacheGeneration(key string) int64 {
	descriptorCache.mu.Lock()
	defer descriptorCache.mu.Unlock()
	return descriptorCache.generation[key]
}

func descriptorCachePut(key string, gen int64, r *resolved) {
	size := approxDescriptorBytes(r.files)

	descriptorCache.mu.Lock()
	defer descriptorCache.mu.Unlock()
	// key was invalidated (Reload) after this resolution started: drop the stale descriptors.
	if descriptorCache.generation[key] != gen {
		return
	}
	if el, ok := descriptorCache.byKey[key]; ok {
		entry := el.Value.(*descriptorCacheEntry)
		descriptorCache.totalBytes += size - entry.bytes
		entry.r, entry.bytes = r, size
		descriptorCache.order.MoveToBack(el)
	} else {
		el := descriptorCache.order.PushBack(&descriptorCacheEntry{key: key, r: r, bytes: size})
		descriptorCache.byKey[key] = el
		descriptorCache.totalBytes += size
	}
	// order.Len() > 1 keeps the entry just inserted even alone over budget: a Source whose descriptor set exceeds
	// maxCachedDescriptorBytes must still hit on its next Call, not be evicted by its own Put.
	for descriptorCache.totalBytes > maxCachedDescriptorBytes && descriptorCache.order.Len() > 1 {
		oldest := descriptorCache.order.Front()
		entry := oldest.Value.(*descriptorCacheEntry)
		descriptorCache.order.Remove(oldest)
		delete(descriptorCache.byKey, entry.key)
		descriptorCache.totalBytes -= entry.bytes
	}
}

func resolveSource(ctx context.Context, src Source) (*resolved, error) {
	key := cacheKey(src)

	if r, ok := descriptorCacheGet(key); ok {
		return r, nil
	}

	// singleflight collapses concurrent resolveSource calls on key into one reflection round trip or .proto parse. The work runs
	// detached from any one caller's ctx: the leader pressing Stop must not fail every other waiter.
	workCtx := context.WithoutCancel(ctx)
	ch := resolveGroup.DoChan(key, func() (any, error) {
		// Re-check: another goroutine may have cached key while this one waited to lead.
		if r, ok := descriptorCacheGet(key); ok {
			return r, nil
		}
		// Captured right before resolving so a concurrent InvalidateCache anywhere in the resolution, even after this call
		// becomes leader, is visible to descriptorCachePut.
		gen := descriptorCacheGeneration(key)

		var r *resolved
		var err error
		switch src.Mode {
		case SourceReflection:
			r, err = resolveReflection(workCtx, src)
		case SourceProto:
			r, err = resolveProto(workCtx, src)
		default:
			return nil, BadRequest(fmt.Sprintf("unrecognised descriptor source %q", src.Mode))
		}
		if err != nil {
			return nil, err
		}

		descriptorCachePut(key, gen, r)
		return r, nil
	})
	select {
	case <-ctx.Done():
		return nil, Cancelled("request was cancelled")
	case res := <-ch:
		if res.Err != nil {
			return nil, res.Err
		}
		return res.Val.(*resolved), nil
	}
}

// InvalidateCache drops one Source's cached descriptors (the UI's Reload). No timer invalidates: a cached-but-stale
// schema silently disagreeing with a live server is worse than one refetch.
func InvalidateCache(src Source) {
	key := cacheKey(src)
	descriptorCache.mu.Lock()
	defer descriptorCache.mu.Unlock()
	// Bumped even though the generation map is never pruned: a resolution already in flight for key must not Put its now stale result.
	descriptorCache.generation[key]++
	if el, ok := descriptorCache.byKey[key]; ok {
		descriptorCache.order.Remove(el)
		delete(descriptorCache.byKey, key)
		descriptorCache.totalBytes -= el.Value.(*descriptorCacheEntry).bytes
	}
}

// Describe resolves src's services and methods from reflection or a compiled .proto; both yield plain protoreflect.FileDescriptors, so one projection serves both.
func Describe(ctx context.Context, src Source) (Schema, error) {
	r, err := resolveSource(ctx, src)
	if err != nil {
		return Schema{}, err
	}
	return projectSchema(r), nil
}

// registerTransitive registers fd and every file it imports into reg, never protoregistry.GlobalFiles, skipping a path already registered.
func registerTransitive(reg *protoregistry.Files, fd protoreflect.FileDescriptor) error {
	if _, err := reg.FindFileByPath(fd.Path()); err == nil {
		return nil
	}
	imports := fd.Imports()
	for i := 0; i < imports.Len(); i++ {
		if err := registerTransitive(reg, imports.Get(i).FileDescriptor); err != nil {
			return err
		}
	}
	if err := reg.RegisterFile(fd); err != nil {
		// A private *protoregistry.Files returns an error here rather than panicking; it becomes a legible E_BAD_REQUEST.
		return SchemaError(fmt.Sprintf("registering %s: %s", fd.Path(), err))
	}
	return nil
}

// projectSchema walks every file in r.files and every service in it: a well-known-type import (timestamp.proto) declares no service and contributes nothing.
func projectSchema(r *resolved) Schema {
	schema := Schema{Mode: r.mode, Warnings: r.warnings, Services: []Service{}}
	r.files.RangeFiles(func(fd protoreflect.FileDescriptor) bool {
		services := fd.Services()
		for i := 0; i < services.Len(); i++ {
			schema.Services = append(schema.Services, projectService(services.Get(i)))
		}
		return true
	})
	return schema
}

func projectService(sd protoreflect.ServiceDescriptor) Service {
	methods := sd.Methods()
	svc := Service{Name: string(sd.Name()), FullName: string(sd.FullName()), Methods: make([]Method, 0, methods.Len())}
	for i := 0; i < methods.Len(); i++ {
		md := methods.Get(i)
		svc.Methods = append(svc.Methods, Method{
			Name:            string(md.Name()),
			FullName:        string(md.FullName()),
			ClientStreaming: md.IsStreamingClient(),
			ServerStreaming: md.IsStreamingServer(),
			InputType:       string(md.Input().FullName()),
			OutputType:      string(md.Output().FullName()),
			RequestTemplate: requestTemplate(md.Input()),
		})
	}
	return svc
}

// requestTemplate is the empty-instance JSON of the input message (EmitUnpopulated, Multiline): one protojson.Marshal over a
// fresh dynamicpb.NewMessage, deliberately not recursive past one level (a self-referential message would not terminate).
func requestTemplate(input protoreflect.MessageDescriptor) string {
	msg := dynamicpb.NewMessage(input)
	opts := protojson.MarshalOptions{EmitUnpopulated: true, Multiline: true, Indent: "  "}
	b, err := opts.Marshal(msg)
	if err != nil {
		return "{}"
	}
	// protojson randomises its whitespace per build; re-indent for stable text.
	var out bytes.Buffer
	if err := json.Indent(&out, b, "", "  "); err != nil {
		return "{}"
	}
	return out.String()
}

func splitFullMethod(fullMethod string) (service protoreflect.FullName, method protoreflect.Name, err error) {
	trimmed := strings.TrimPrefix(fullMethod, "/")
	idx := strings.LastIndex(trimmed, "/")
	if idx < 0 || idx == len(trimmed)-1 {
		return "", "", BadRequest(`method must be of the form "pkg.Service/Method"`)
	}
	return protoreflect.FullName(trimmed[:idx]), protoreflect.Name(trimmed[idx+1:]), nil
}

// resolveMethod finds the method descriptor for a "/pkg.Service/Method" full method through Describe's cached resolution,
// so a Call following a Describe costs no second reflection round trip.
func resolveMethod(ctx context.Context, src Source, fullMethod string) (protoreflect.MethodDescriptor, error) {
	svcName, methodName, err := splitFullMethod(fullMethod)
	if err != nil {
		return nil, err
	}
	r, err := resolveSource(ctx, src)
	if err != nil {
		return nil, err
	}
	desc, err := r.files.FindDescriptorByName(svcName)
	if err != nil {
		return nil, SchemaError(fmt.Sprintf("service %s not found in the resolved schema: %s", svcName, err))
	}
	svc, ok := desc.(protoreflect.ServiceDescriptor)
	if !ok {
		return nil, SchemaError(fmt.Sprintf("%s is not a service", svcName))
	}
	method := svc.Methods().ByName(methodName)
	if method == nil {
		return nil, SchemaError(fmt.Sprintf("method %s not found on service %s", methodName, svcName))
	}
	return method, nil
}
