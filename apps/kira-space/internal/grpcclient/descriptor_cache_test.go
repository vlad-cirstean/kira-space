package grpcclient

import (
	"container/list"
	"context"
	"strconv"
	"testing"
)

func TestCacheKey_IgnoresMetadataValues(t *testing.T) {
	base := Source{
		Mode: SourceReflection, Target: "api.example.com:443",
		Metadata: []MetaPair{{Name: "authorization", Value: "Bearer guid-1111"}},
	}
	sameNameDifferentValue := Source{
		Mode: SourceReflection, Target: "api.example.com:443",
		Metadata: []MetaPair{{Name: "authorization", Value: "Bearer guid-2222"}},
	}
	differentName := Source{
		Mode: SourceReflection, Target: "api.example.com:443",
		Metadata: []MetaPair{{Name: "x-tenant-id", Value: "Bearer guid-1111"}},
	}

	if cacheKey(base) != cacheKey(sameNameDifferentValue) {
		t.Errorf("cacheKey differs when only a metadata *value* changes — a dynamic value (e.g. {{$guid}}) would defeat the cache on every call")
	}
	if cacheKey(base) == cacheKey(differentName) {
		t.Errorf("cacheKey is identical when the metadata *name* changes — names should still distinguish two Sources")
	}
}

func TestCacheKey_ProtoModeIgnoresTargetAndMetadata(t *testing.T) {
	describeShaped := Source{
		Mode:        SourceProto,
		Target:      "{{grpcHost}}:443", // Describe sends the target unresolved
		Metadata:    nil,                // Describe sends no metadata
		ProtoPath:   "/tmp/service.proto",
		ImportPaths: []string{"/tmp/protos"},
	}
	callShaped := Source{
		Mode:        SourceProto,
		Target:      "api.example.com:443", // Call sends the resolved target
		Metadata:    []MetaPair{{Name: "authorization", Value: "Bearer resolved-token"}},
		ProtoPath:   "/tmp/service.proto",
		ImportPaths: []string{"/tmp/protos"},
	}

	if cacheKey(describeShaped) != cacheKey(callShaped) {
		t.Errorf("proto-mode cacheKey differs between Describe's and Call's shape of the same Source")
	}
}

func TestInvalidateCache_ProtoModeEvictsEntryCallWouldUse(t *testing.T) {
	descriptorCache.mu.Lock()
	descriptorCache.byKey = map[string]*list.Element{}
	descriptorCache.order.Init()
	descriptorCache.mu.Unlock()

	describeShaped := Source{Mode: SourceProto, ProtoPath: "/tmp/service.proto"}
	callShaped := Source{
		Mode:      SourceProto,
		Target:    "api.example.com:443",
		Metadata:  []MetaPair{{Name: "authorization", Value: "Bearer x"}},
		ProtoPath: "/tmp/service.proto",
	}

	descriptorCachePut(cacheKey(describeShaped), descriptorCacheGeneration(cacheKey(describeShaped)), &resolved{})
	if _, ok := descriptorCacheGet(cacheKey(callShaped)); !ok {
		t.Fatalf("Call's shape should hit the entry Describe populated")
	}

	InvalidateCache(describeShaped)

	if _, ok := descriptorCacheGet(cacheKey(callShaped)); ok {
		t.Errorf("InvalidateCache(describeShaped) left behind an entry Call's shape would still resolve against")
	}
}

func TestDescriptorCache_EvictsLeastRecentlyUsedPastByteBudget(t *testing.T) {
	protoPath := writeProto(t, "echo.proto", echoProtoSource)
	compiled, err := resolveProto(context.Background(), Source{Mode: SourceProto, ProtoPath: protoPath})
	if err != nil {
		t.Fatalf("resolveProto: %v", err)
	}
	entryBytes := approxDescriptorBytes(compiled.files)
	if entryBytes == 0 {
		t.Fatal("a real compiled descriptor set has a nonzero approximate size — fixture is broken")
	}

	const capacity = 3
	origBudget := maxCachedDescriptorBytes
	maxCachedDescriptorBytes = entryBytes * capacity
	t.Cleanup(func() { maxCachedDescriptorBytes = origBudget })

	descriptorCache.mu.Lock()
	descriptorCache.byKey = map[string]*list.Element{}
	descriptorCache.order.Init()
	descriptorCache.totalBytes = 0
	descriptorCache.mu.Unlock()

	keys := make([]string, 0, capacity+5)
	for i := 0; i < capacity+5; i++ {
		key := "synthetic-key-" + strconv.Itoa(i)
		keys = append(keys, key)
		descriptorCachePut(key, descriptorCacheGeneration(key), compiled)
	}

	if _, ok := descriptorCacheGet(keys[5]); !ok {
		t.Fatalf("keys[5] (%s) should still be cached before the touch", keys[5])
	}
	descriptorCachePut("one-more-key", descriptorCacheGeneration("one-more-key"), compiled)

	if _, ok := descriptorCacheGet(keys[5]); !ok {
		t.Errorf("keys[5] was evicted despite being touched (moved to most-recently-used) just before the insert that should have evicted keys[6] instead")
	}
	if _, ok := descriptorCacheGet(keys[6]); ok {
		t.Errorf("keys[6] should have been evicted as the true least-recently-used entry, but is still cached")
	}

	// The cache's tracked byte total never grew past its budget at any point, and stays in sync
	// with what is actually still cached.
	descriptorCache.mu.Lock()
	total, count := descriptorCache.totalBytes, descriptorCache.order.Len()
	descriptorCache.mu.Unlock()
	if total > maxCachedDescriptorBytes {
		t.Errorf("totalBytes = %d, want at most the %d-byte budget", total, maxCachedDescriptorBytes)
	}
	if int64(count) != capacity {
		t.Errorf("cached entry count = %d, want exactly %d (capacity entries of equal size)", count, capacity)
	}
	if total != int64(count)*entryBytes {
		t.Errorf("totalBytes = %d, want %d (tracked total out of sync with what's cached)", total, int64(count)*entryBytes)
	}
}

func TestDescriptorCache_SingleOversizedEntrySurvivesItsOwnPut(t *testing.T) {
	protoPath := writeProto(t, "echo.proto", echoProtoSource)
	compiled, err := resolveProto(context.Background(), Source{Mode: SourceProto, ProtoPath: protoPath})
	if err != nil {
		t.Fatalf("resolveProto: %v", err)
	}
	entryBytes := approxDescriptorBytes(compiled.files)

	origBudget := maxCachedDescriptorBytes
	maxCachedDescriptorBytes = entryBytes / 2 // deliberately smaller than the one entry
	t.Cleanup(func() { maxCachedDescriptorBytes = origBudget })

	descriptorCache.mu.Lock()
	descriptorCache.byKey = map[string]*list.Element{}
	descriptorCache.order.Init()
	descriptorCache.totalBytes = 0
	descriptorCache.mu.Unlock()

	descriptorCachePut("oversized", descriptorCacheGeneration("oversized"), compiled)

	if _, ok := descriptorCacheGet("oversized"); !ok {
		t.Error("the single entry just inserted was evicted by its own Put despite exceeding the budget alone")
	}
}
