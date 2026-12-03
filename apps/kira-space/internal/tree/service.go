// Package tree caches children, describe and definition reads in MetadataCacheRepo, falling to the
// engine on a miss, bypass or invalid row.
package tree

import (
	"context"
	"encoding/json"
	"errors"
	"time"

	"github.com/kirathecat/kira-studio/internal/kiratime"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// Connected is the one thing tree needs from the connections service.
type Connected interface {
	StateOf(connectionID string) model.ConnectionState
}

// Backend is the adapter tree slice this service calls; *adapterhost.Router satisfies it.
type Backend interface {
	Children(ctx context.Context, connectionID string, path model.NodePath) (adapters.TreeChildren, error)
	Describe(ctx context.Context, connectionID string, path model.NodePath, tabID *string) (model.ObjectMeta, error)
	Definition(ctx context.Context, connectionID string, path model.NodePath, tabID *string) (model.ObjectDefinition, error)
	// SchemaColumns is the schema-wide sibling of Describe.
	SchemaColumns(ctx context.Context, connectionID string, path model.NodePath) ([]model.RelationColumns, error)
	// KeyTypes is per-key type batch — each path's engine-level value type, in order.
	KeyTypes(ctx context.Context, connectionID string, paths []model.NodePath) ([]string, error)
}

type ChildrenResult struct {
	Nodes     []model.TreeNode `json:"nodes"`
	Source    string           `json:"source"` // "cache" | "server"
	Truncated bool             `json:"truncated"`
}

type DescribeResult struct {
	Meta   model.ObjectMeta `json:"meta"`
	Source string           `json:"source"`
}

type DefinitionResult struct {
	Definition model.ObjectDefinition `json:"definition"`
	Source     string                 `json:"source"`
}

// SchemaColumnsResult is the cache-aside result for the "columns" kind.
type SchemaColumnsResult struct {
	Relations []model.RelationColumns `json:"relations"`
	Source    string                  `json:"source"`
}

type Service struct {
	conns   *repos.ConnectionsRepo
	meta    *repos.MetadataCacheRepo
	backend Backend
	states  Connected
}

func New(conns *repos.ConnectionsRepo, meta *repos.MetadataCacheRepo, backend Backend, states Connected) *Service {
	return &Service{conns: conns, meta: meta, backend: backend, states: states}
}

// wrapErr ensures every error crossing out of this package is an *ipcerr.Error.
func wrapErr(err error) error {
	var ae *adapters.Error
	if errors.As(err, &ae) {
		return ipcerr.New(string(ae.Code), ae.Message)
	}
	return ipcerr.Wrap(err)
}

// requireConnected returns the connection's Name, or the id itself if the row is gone, matching
// ipcerr.Disconnected's text.
func (s *Service) requireConnected(connectionID string) error {
	if s.states.StateOf(connectionID).Status == "connected" {
		return nil
	}
	name := connectionID
	if summary, err := s.conns.Get(connectionID); err == nil && summary != nil {
		name = summary.Name
	}
	return ipcerr.Disconnected(name)
}

// freshnessFloor is the connection's latest establish time; a cached payload before it is stale.
func (s *Service) freshnessFloor(connectionID string) (string, bool) {
	st := s.states.StateOf(connectionID)
	if st.Status != "connected" {
		return "", false
	}
	return kiratime.FormatISO(time.UnixMilli(st.Since)), true
}

// getCached bypasses, never drops, a payload older than the connection's Since; fetchedAt compares
// as fixed-width UTC strings, missing is stale.
func (s *Service) getCached(connectionID, path, kind string) (json.RawMessage, bool) {
	raw, fetchedAt, err := s.meta.Get(connectionID, path, kind)
	if err != nil || raw == nil {
		return nil, false
	}
	if floor, ok := s.freshnessFloor(connectionID); ok && fetchedAt < floor {
		return nil, false
	}
	return raw, true
}

// tryCache returns the floor-checked row, dropping it when unmarshal or validation fails.
func tryCache[T any](s *Service, connectionID, path, kind string, unmarshal func(raw json.RawMessage) (T, bool)) (T, bool) {
	var zero T
	raw, ok := s.getCached(connectionID, path, kind)
	if !ok {
		return zero, false
	}
	if v, ok := unmarshal(raw); ok {
		return v, true
	}
	_ = s.meta.Drop(connectionID, path)
	return zero, false
}

// resolvePath is the connected-check and path-decode step, run after a cache miss.
func (s *Service) resolvePath(connectionID, path string) (model.NodePath, error) {
	if err := s.requireConnected(connectionID); err != nil {
		return model.NodePath{}, err
	}
	nodePath, err := model.DecodePath(connectionID, path)
	if err != nil {
		return model.NodePath{}, ipcerr.BadRequest(err.Error())
	}
	return nodePath, nil
}

// sinceEpoch is the connection's reconnect epoch; valid only after requireConnected, since
// StateOf's disconnected fallback stamps a fresh time.
func (s *Service) sinceEpoch(connectionID string) int64 {
	return s.states.StateOf(connectionID).Since
}

// putIfSinceUnchanged stores only if Since is unchanged since the fetch began, else an old-target
// listing would count as fresh.
func (s *Service) putIfSinceUnchanged(connectionID, path, kind string, since int64, encoded []byte) {
	if s.sinceEpoch(connectionID) != since {
		return
	}
	_ = s.meta.Put(connectionID, path, kind, encoded)
}

// cacheAside resolves the path, captures Since, loads, then stores the result if Since has not
// moved.
func cacheAside[T any](s *Service, connectionID, path, kind string, load func(nodePath model.NodePath) (T, error)) (T, error) {
	var zero T
	nodePath, err := s.resolvePath(connectionID, path)
	if err != nil {
		return zero, err
	}
	since := s.sinceEpoch(connectionID)
	v, err := load(nodePath)
	if err != nil {
		return zero, wrapErr(err)
	}
	if encoded, err := json.Marshal(v); err == nil {
		s.putIfSinceUnchanged(connectionID, path, kind, since, encoded)
	}
	return v, nil
}

// Children never caches a truncated listing, and a truncated refresh drops any older complete row.
func (s *Service) Children(ctx context.Context, connectionID, path string, refresh bool) (ChildrenResult, error) {
	if !refresh {
		if nodes, ok := tryCache(s, connectionID, path, "children", func(raw json.RawMessage) ([]model.TreeNode, bool) {
			var nodes []model.TreeNode
			return nodes, json.Unmarshal(raw, &nodes) == nil && model.ValidateTreeNodes(nodes)
		}); ok {
			return ChildrenResult{Nodes: nodes, Source: "cache", Truncated: false}, nil
		}
	}
	nodePath, err := s.resolvePath(connectionID, path)
	if err != nil {
		return ChildrenResult{}, err
	}
	since := s.sinceEpoch(connectionID)
	result, err := s.backend.Children(ctx, connectionID, nodePath)
	if err != nil {
		return ChildrenResult{}, wrapErr(err)
	}
	truncated := result.Truncated != nil && *result.Truncated
	if truncated {
		_ = s.meta.Drop(connectionID, path)
	} else if encoded, err := json.Marshal(result.Nodes); err == nil {
		s.putIfSinceUnchanged(connectionID, path, "children", since, encoded)
	}
	return ChildrenResult{Nodes: result.Nodes, Source: "server", Truncated: truncated}, nil
}

// Describe tags the op-log row with tabId so the tab's RunState finds its duration; cache hits tag
// nothing.
func (s *Service) Describe(ctx context.Context, connectionID, path string, refresh bool, tabID *string) (DescribeResult, error) {
	if !refresh {
		if meta, ok := tryCache(s, connectionID, path, "describe", func(raw json.RawMessage) (model.ObjectMeta, bool) {
			var meta model.ObjectMeta
			return meta, json.Unmarshal(raw, &meta) == nil && model.ValidateObjectMeta(&meta)
		}); ok {
			return DescribeResult{Meta: meta, Source: "cache"}, nil
		}
	}
	meta, err := cacheAside(s, connectionID, path, "describe", func(nodePath model.NodePath) (model.ObjectMeta, error) {
		return s.backend.Describe(ctx, connectionID, nodePath, tabID)
	})
	if err != nil {
		return DescribeResult{}, err
	}
	return DescribeResult{Meta: meta, Source: "server"}, nil
}

// Definition returns an object's definition, cached like Describe.
func (s *Service) Definition(ctx context.Context, connectionID, path string, refresh bool, tabID *string) (DefinitionResult, error) {
	if !refresh {
		if def, ok := tryCache(s, connectionID, path, "definition", func(raw json.RawMessage) (model.ObjectDefinition, bool) {
			var def model.ObjectDefinition
			return def, json.Unmarshal(raw, &def) == nil && model.ValidateObjectDefinition(&def)
		}); ok {
			return DefinitionResult{Definition: def, Source: "cache"}, nil
		}
	}
	definition, err := cacheAside(s, connectionID, path, "definition", func(nodePath model.NodePath) (model.ObjectDefinition, error) {
		return s.backend.Definition(ctx, connectionID, nodePath, tabID)
	})
	if err != nil {
		return DefinitionResult{}, err
	}
	return DefinitionResult{Definition: definition, Source: "server"}, nil
}

// SchemaColumns caches one row per path; a row per relation would evict children from the 200-row
// budget.
func (s *Service) SchemaColumns(ctx context.Context, connectionID, path string, refresh bool) (SchemaColumnsResult, error) {
	if !refresh {
		if rels, ok := tryCache(s, connectionID, path, "columns", func(raw json.RawMessage) ([]model.RelationColumns, bool) {
			var rels []model.RelationColumns
			return rels, json.Unmarshal(raw, &rels) == nil && model.ValidateRelationColumns(rels)
		}); ok {
			return SchemaColumnsResult{Relations: rels, Source: "cache"}, nil
		}
	}
	relations, err := cacheAside(s, connectionID, path, "columns", func(nodePath model.NodePath) ([]model.RelationColumns, error) {
		relations, err := s.backend.SchemaColumns(ctx, connectionID, nodePath)
		if err != nil {
			return nil, err
		}
		if relations == nil {
			relations = []model.RelationColumns{}
		}
		return relations, nil
	})
	if err != nil {
		return SchemaColumnsResult{}, err
	}
	return SchemaColumnsResult{Relations: relations, Source: "server"}, nil
}

// KeyTypes batches up to 200 sibling paths uncached: a window has no single node identity.
func (s *Service) KeyTypes(ctx context.Context, connectionID string, paths []string) ([]string, error) {
	if err := s.requireConnected(connectionID); err != nil {
		return nil, err
	}
	nodePaths := make([]model.NodePath, len(paths))
	for i, p := range paths {
		nodePath, err := model.DecodePath(connectionID, p)
		if err != nil {
			return nil, ipcerr.BadRequest(err.Error())
		}
		nodePaths[i] = nodePath
	}
	types, err := s.backend.KeyTypes(ctx, connectionID, nodePaths)
	if err != nil {
		return nil, wrapErr(err)
	}
	if types == nil {
		types = []string{}
	}
	return types, nil
}

// Invalidate drops L1 for one node (path non-nil) or the whole connection (path nil).
func (s *Service) Invalidate(connectionID string, path *string) error {
	if path == nil {
		return ipcerr.Wrap(s.meta.DropConnection(connectionID))
	}
	return ipcerr.Wrap(s.meta.Drop(connectionID, *path))
}
