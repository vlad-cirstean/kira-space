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

// MetaPair is a gRPC metadata pair passed across the wire both ways, so it carries JSON tags
// directly.
type MetaPair struct {
	Name  string `json:"name"`
	Value string `json:"value"`
}

// TLSConfig is the dial-time TLS decision; InsecureSkipVerify is deliberately absent: verification
// has no per-request opt-out.
type TLSConfig struct {
	Enabled    bool   `json:"enabled"`
	CAFile     string `json:"caFile"`
	ServerName string `json:"serverName"`
}

type Source struct {
	Mode SourceMode

	Target   string
	TLS      TLSConfig
	Metadata []MetaPair

	ProtoPath   string
	ImportPaths []string
}

// Schema is the projection the renderer browses, never a descriptor: the renderer must not parse a
// wire protocol, and sets are megabytes.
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
	// RequestTemplate is the input message's empty JSON the editor seeds; not recursive, so nested
	// messages render {}.
	RequestTemplate string `json:"requestTemplate"`
}

// CallResult is a call's terminal outcome: a non-OK status lives here, not in the error;
// MessageCount and MessageBytes are uncapped totals.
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

// Message is one call message: wire size (encoded length, no stats.Handler) and arrival offset from
// the call start.
type Message struct {
	Seq       int    `json:"seq"`
	JSON      string `json:"json"`
	WireBytes int    `json:"wireBytes"`
	OffsetMs  int64  `json:"offsetMs"`
}

// resolved is one Source's descriptors in a private *protoregistry.Files, as GlobalFiles panics on
// duplicate paths and two users' .proto files may share a package.
type resolved struct {
	files    *protoregistry.Files
	mode     string
	warnings []string
}

// maxCachedDescriptorBytes bounds descriptorCache by size, as a fixed count cannot fit one huge
// registry versus many small ones.
var maxCachedDescriptorBytes int64 = 64 * 1024 * 1024 // 64 MiB

// descriptorCache is keyed by a SHA-256 of the Source's fields so secrets stay out of the map.
var descriptorCache = struct {
	mu         sync.Mutex
	byKey      map[string]*list.Element // Value is *descriptorCacheEntry
	order      *list.List               // front = least recently used, back = most recently used
	totalBytes int64
	// generation is the never-pruned staleness guard: descriptorCachePut skips the Put if
	// InvalidateCache bumped it since resolveSource captured it.
	generation map[string]int64
}{byKey: map[string]*list.Element{}, order: list.New(), generation: map[string]int64{}}

// or parse.
var resolveGroup singleflight.Group

type descriptorCacheEntry struct {
	key   string
	r     *resolved
	bytes int64
}

// costs 0.
func approxDescriptorBytes(files *protoregistry.Files) int64 {
	var total int64
	files.RangeFiles(func(fd protoreflect.FileDescriptor) bool {
		total += int64(proto.Size(protodesc.ToFileDescriptorProto(fd)))
		return true
	})
	return total
}

// cacheKey omits metadata values (a per-call {{$guid}} would defeat Describe-then-Call sharing) and
// hashes only src's mode fields, as hashing both split the keys.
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

// unchanged.
func descriptorCacheGeneration(key string) int64 {
	descriptorCache.mu.Lock()
	defer descriptorCache.mu.Unlock()
	return descriptorCache.generation[key]
}

func descriptorCachePut(key string, gen int64, r *resolved) {
	size := approxDescriptorBytes(r.files)

	descriptorCache.mu.Lock()
	defer descriptorCache.mu.Unlock()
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
	// order.Len() > 1 keeps the entry just inserted even alone over budget, so an oversized Source
	// still hits next Call.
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

	// singleflight collapses concurrent resolutions of key; the work runs detached from any
	// caller's ctx, so the leader's Stop fails no waiter.
	workCtx := context.WithoutCancel(ctx)
	ch := resolveGroup.DoChan(key, func() (any, error) {
		if r, ok := descriptorCacheGet(key); ok {
			return r, nil
		}
		// Captured right before resolving so an InvalidateCache during it, even after becoming
		// leader, is visible to descriptorCachePut.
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

// InvalidateCache drops one Source's descriptors (the UI's Reload); no timer, as a stale schema
// silently disagreeing with the server is worse than a refetch.
func InvalidateCache(src Source) {
	key := cacheKey(src)
	descriptorCache.mu.Lock()
	defer descriptorCache.mu.Unlock()
	// result.
	descriptorCache.generation[key]++
	if el, ok := descriptorCache.byKey[key]; ok {
		descriptorCache.order.Remove(el)
		delete(descriptorCache.byKey, key)
		descriptorCache.totalBytes -= el.Value.(*descriptorCacheEntry).bytes
	}
}

// Describe resolves services and methods from reflection or a .proto; both yield plain
// FileDescriptors, so one projection serves both.
func Describe(ctx context.Context, src Source) (Schema, error) {
	r, err := resolveSource(ctx, src)
	if err != nil {
		return Schema{}, err
	}
	return projectSchema(r), nil
}

// registerTransitive registers fd and its imports into reg, never GlobalFiles, skipping registered
// paths.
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
		// A private *protoregistry.Files errors rather than panics, becoming a legible
		// E_BAD_REQUEST.
		return SchemaError(fmt.Sprintf("registering %s: %s", fd.Path(), err))
	}
	return nil
}

// nothing.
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

// requestTemplate marshals a fresh dynamicpb message once, not recursive past one level (a
// self-referential message would not terminate).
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

// Describe costs no second round trip.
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
