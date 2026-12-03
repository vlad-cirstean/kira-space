package adapters

import (
	"fmt"
	"slices"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// Shared path-depth errors for Children; a shared walker was declined, as adapters acquire
// connections differently.

// UnexpectedPathKind is the shared segment-kind mismatch error, naming the root or depth N.
func UnexpectedPathKind(depth int, kind string) error {
	if depth == 0 {
		return New(CodeNotFound, "unexpected root path segment kind: "+kind, nil)
	}
	return Contract(fmt.Sprintf("unexpected path segment kind at depth %d: %s", depth, kind), nil)
}

// LeafChildren is the relational adapters' shared Children leaf check: leafKinds have none, else
// CodeNotFound.
func LeafChildren(kind string, leafKinds map[string]bool) (TreeChildren, error) {
	if leafKinds[kind] {
		return TreeChildren{Nodes: []model.TreeNode{}}, nil
	}
	return TreeChildren{}, New(CodeNotFound, "unexpected object kind: "+kind, nil)
}

// PathPart is one position RequirePath checks: Label for errors, Kinds the accepted set (nil
// accepts any).
type PathPart struct {
	Label string
	Kinds []string
}

// Seg is the common PathPart: Kinds defaults to {label}, one position accepting exactly one Kind.
func Seg(label string, kinds ...string) PathPart {
	if len(kinds) == 0 {
		kinds = []string{label}
	}
	return PathPart{Label: label, Kinds: kinds}
}

// AnySeg is a PathPart that accepts any Kind at that position.
func AnySeg(label string) PathPart {
	return PathPart{Label: label}
}

// RequirePath checks path has exactly len(parts) segments, each of an accepted Kind, and returns
// them.
func RequirePath(path model.NodePath, op string, parts ...PathPart) ([]model.PathSegment, error) {
	if len(path.Segments) == len(parts) && kindsMatch(path.Segments, parts) {
		return path.Segments, nil
	}
	return nil, pathErr(path, op, parts)
}

// RequirePathPrefix is RequirePath's rooted variant: path may be deeper than len(parts), only its
// first len(parts) segments are checked.
func RequirePathPrefix(path model.NodePath, op string, parts ...PathPart) ([]model.PathSegment, error) {
	if len(path.Segments) >= len(parts) && kindsMatch(path.Segments, parts) {
		return path.Segments, nil
	}
	return nil, pathErr(path, op, parts)
}

func kindsMatch(segs []model.PathSegment, parts []PathPart) bool {
	for i, part := range parts {
		if len(part.Kinds) == 0 {
			continue
		}
		if !slices.Contains(part.Kinds, segs[i].Kind) {
			return false
		}
	}
	return true
}

func pathErr(path model.NodePath, op string, parts []PathPart) error {
	labels := make([]string, len(parts))
	for i, part := range parts {
		labels[i] = part.Label
	}
	return New(CodeNotFound, op+" requires a "+strings.Join(labels, "/")+" path, got: "+model.EncodePath(path.Segments), nil)
}
