package configfs

import (
	"bytes"
	"errors"
	"fmt"

	"go.yaml.in/yaml/v3"
)

// ErrNotMapping marks an edit whose path crosses a value that is not a mapping.
var ErrNotMapping = errors.New("configfs: the path crosses a value that is not a mapping")

// Unset removes the key instead (Value ignored); an emptied, comment-free parent mapping goes too,
// and a missing key is a no-op.
type NodeSet struct {
	Path  []string
	Value any
	Unset bool
}

// EditYAML applies sets to a YAML mapping in order, creating missing parents; comments and key
// order outside the edits stay.
func EditYAML(src []byte, sets []NodeSet) ([]byte, error) {
	doc, root, err := ParseMapping(src)
	if err != nil {
		return nil, err
	}
	for _, s := range sets {
		if len(s.Path) == 0 {
			return nil, fmt.Errorf("configfs: edit: empty path")
		}
		if s.Unset {
			unsetNode(root, s.Path)
			continue
		}
		val, err := ValueNode(s.Value)
		if err != nil {
			return nil, err
		}
		if err := setNode(root, s.Path, val); err != nil {
			return nil, err
		}
	}
	return EncodeYAML(doc)
}

// ParseMapping parses src; the document must hold one mapping (ErrNotMapping otherwise).
func ParseMapping(src []byte) (doc, root *yaml.Node, err error) {
	doc = &yaml.Node{}
	if err := yaml.Unmarshal(src, doc); err != nil {
		return nil, nil, fmt.Errorf("configfs: parse: %w", err)
	}
	if len(doc.Content) != 1 || doc.Content[0].Kind != yaml.MappingNode {
		return nil, nil, ErrNotMapping
	}
	return doc, doc.Content[0], nil
}

// EncodeYAML encodes v (a *yaml.Node or any value) with 2-space indent.
func EncodeYAML(v any) ([]byte, error) {
	var out bytes.Buffer
	enc := yaml.NewEncoder(&out)
	enc.SetIndent(2)
	if err := enc.Encode(v); err != nil {
		return nil, fmt.Errorf("configfs: encode: %w", err)
	}
	if err := enc.Close(); err != nil {
		return nil, fmt.Errorf("configfs: encode: %w", err)
	}
	return out.Bytes(), nil
}

// MapIndex returns the index of key's value in mapping m's Content, or -1.
func MapIndex(m *yaml.Node, key string) int {
	for i := 0; i+1 < len(m.Content); i += 2 {
		if m.Content[i].Value == key {
			return i + 1
		}
	}
	return -1
}

// SetKey replaces key's value, carrying the old value's Head, Line and Foot comments; a missing key
// is appended.
func SetKey(m *yaml.Node, key string, val *yaml.Node) {
	at := MapIndex(m, key)
	if at < 0 {
		m.Content = append(m.Content, &yaml.Node{Kind: yaml.ScalarNode, Tag: "!!str", Value: key}, val)
		return
	}
	old := m.Content[at]
	if old != val {
		val.HeadComment, val.LineComment, val.FootComment = old.HeadComment, old.LineComment, old.FootComment
		// The encoder drops a block collection's line comment or prints it after the next key.
		// The key line holds it.
		if block := val.Kind == yaml.SequenceNode || val.Kind == yaml.MappingNode; block && val.Style&yaml.FlowStyle == 0 && val.LineComment != "" {
			key := m.Content[at-1]
			if key.LineComment == "" {
				key.LineComment = val.LineComment
			}
			val.LineComment = ""
		}
	}
	m.Content[at] = val
}

// RemoveKey removes key; a comment above the first key (the file header) moves to the next key.
func RemoveKey(m *yaml.Node, key string) bool {
	at := MapIndex(m, key)
	if at < 0 {
		return false
	}
	i := at - 1
	if head := m.Content[i].HeadComment; i == 0 && head != "" && len(m.Content) > 2 {
		next := m.Content[2]
		if next.HeadComment != "" {
			head += "\n" + next.HeadComment
		}
		next.HeadComment = head
	}
	m.Content = append(m.Content[:i], m.Content[i+2:]...)
	return true
}

func setNode(m *yaml.Node, path []string, val *yaml.Node) error {
	key := path[0]
	if len(path) == 1 {
		SetKey(m, key, val)
		return nil
	}
	at := MapIndex(m, key)
	if at < 0 {
		child := &yaml.Node{Kind: yaml.MappingNode, Tag: "!!map"}
		m.Content = append(m.Content, &yaml.Node{Kind: yaml.ScalarNode, Tag: "!!str", Value: key}, child)
		return setNode(child, path[1:], val)
	}
	child := m.Content[at]
	if child.Kind != yaml.MappingNode {
		return ErrNotMapping
	}
	child.Style = 0 // a flow mapping `{}` grows block keys
	return setNode(child, path[1:], val)
}

// unsetNode removes the key at path and prunes parents it leaves empty and uncommented.
func unsetNode(m *yaml.Node, path []string) {
	at := MapIndex(m, path[0])
	if at < 0 {
		return
	}
	if len(path) > 1 {
		child := m.Content[at]
		if child.Kind != yaml.MappingNode {
			return
		}
		unsetNode(child, path[1:])
		if len(child.Content) > 0 || hasComment(m.Content[at-1]) || hasComment(child) {
			return
		}
	}
	RemoveKey(m, path[0])
}

func hasComment(n *yaml.Node) bool {
	return n.HeadComment != "" || n.LineComment != "" || n.FootComment != ""
}

// ValueNode renders v through RenderYAML, so quoting and block scalars match a whole file.
func ValueNode(v any) (*yaml.Node, error) {
	text, err := RenderYAML(v, "")
	if err != nil {
		return nil, err
	}
	var doc yaml.Node
	if err := yaml.Unmarshal(text, &doc); err != nil || len(doc.Content) != 1 {
		return nil, fmt.Errorf("configfs: render node: %v", err)
	}
	return doc.Content[0], nil
}
