package apifiles

import (
	"bytes"
	"encoding/json"
	"errors"

	"go.yaml.in/yaml/v3"

	"github.com/kirathecat/kira-studio/internal/configfs"
)

// Edit errors, matched with errors.Is.
var (
	ErrItemGone  = errors.New("apifiles: the item is not in the file")
	ErrNotFolder = errors.New("apifiles: the parent is not a folder")
	ErrProtocol  = errors.New("apifiles: the item holds the other protocol")
)

func findItem(seq *yaml.Node, id string) *yaml.Node {
	if seq == nil || seq.Kind != yaml.SequenceNode {
		return nil
	}
	for _, it := range seq.Content {
		if it.Kind != yaml.MappingNode {
			continue
		}
		if i := configfs.MapIndex(it, "id"); i >= 0 && it.Content[i].Value == id {
			return it
		}
		if i := configfs.MapIndex(it, "items"); i >= 0 {
			if found := findItem(it.Content[i], id); found != nil {
				return found
			}
		}
	}
	return nil
}

func rootItems(root *yaml.Node) *yaml.Node {
	if i := configfs.MapIndex(root, "items"); i >= 0 {
		return root.Content[i]
	}
	return nil
}

// ItemExpect is what the caller last read of one saved request: every non-nil part must still hold.
type ItemExpect struct {
	Name *string
	HTTP *HTTP
	GRPC *GRPC
}

// itemDiffers reports whether the item no longer holds expect; nodes compare as file-model JSON so
// defaults agree.
func itemDiffers(src []byte, id string, expect ItemExpect) (bool, error) {
	_, root, err := configfs.ParseMapping(src)
	if err != nil {
		return false, err
	}
	item := findItem(rootItems(root), id)
	if item == nil {
		return false, ErrItemGone
	}
	if expect.Name != nil {
		n := configfs.MapIndex(item, "name")
		if n < 0 || item.Content[n].Value != *expect.Name {
			return true, nil
		}
	}
	if expect.HTTP != nil {
		if differs, err := nodeDiffers(item, "http", *expect.HTTP); differs || err != nil {
			return differs, err
		}
	}
	if expect.GRPC != nil {
		return nodeDiffers(item, "grpc", *expect.GRPC)
	}
	return false, nil
}

func nodeDiffers[T any](item *yaml.Node, key string, expect T) (bool, error) {
	at := configfs.MapIndex(item, key)
	if at < 0 {
		return false, ErrProtocol
	}
	var stored T
	if err := item.Content[at].Decode(&stored); err != nil {
		return false, err
	}
	a, err := json.Marshal(stored)
	if err != nil {
		return false, err
	}
	b, err := json.Marshal(expect)
	if err != nil {
		return false, err
	}
	return !bytes.Equal(a, b), nil
}

// replaceRequest swaps the item's name and http or grpc node; comments outside it stay.
func replaceRequest(src []byte, id, name string, http *HTTP, grpc *GRPC) ([]byte, error) {
	doc, root, err := configfs.ParseMapping(src)
	if err != nil {
		return nil, err
	}
	item := findItem(rootItems(root), id)
	if item == nil {
		return nil, ErrItemGone
	}
	key, value := "http", any(http)
	if grpc != nil {
		key, value = "grpc", grpc
	}
	if configfs.MapIndex(item, key) < 0 {
		return nil, ErrProtocol
	}
	node, err := configfs.ValueNode(value)
	if err != nil {
		return nil, err
	}
	configfs.SetKey(item, key, node)
	if n := configfs.MapIndex(item, "name"); n >= 0 {
		item.Content[n].Value, item.Content[n].Tag, item.Content[n].Style = name, "!!str", 0
	}
	return configfs.EncodeYAML(doc)
}

func appendItem(src []byte, parentID string, item Item) ([]byte, error) {
	doc, root, err := configfs.ParseMapping(src)
	if err != nil {
		return nil, err
	}
	var seq *yaml.Node
	if parentID == "" {
		if seq = rootItems(root); seq == nil {
			seq = &yaml.Node{Kind: yaml.SequenceNode, Tag: "!!seq"}
			root.Content = append(root.Content, &yaml.Node{Kind: yaml.ScalarNode, Tag: "!!str", Value: "items"}, seq)
		}
	} else {
		parent := findItem(rootItems(root), parentID)
		if parent == nil {
			return nil, ErrItemGone
		}
		i := configfs.MapIndex(parent, "items")
		if i < 0 {
			return nil, ErrNotFolder
		}
		seq = parent.Content[i]
	}
	if seq.Kind != yaml.SequenceNode {
		return nil, ErrNotFolder
	}
	node, err := configfs.ValueNode(item)
	if err != nil {
		return nil, err
	}
	seq.Style = 0
	seq.Content = append(seq.Content, node)
	return configfs.EncodeYAML(doc)
}
