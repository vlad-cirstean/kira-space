package kafka

import (
	"context"
	"sort"
	"strconv"
	"strings"

	"github.com/twmb/franz-go/pkg/kadm"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// isInternalGroup marks internal groups by name: kadm.ListedGroup has no broker-supplied internal flag, unlike topics.
func isInternalGroup(name string) bool {
	return strings.HasPrefix(name, "__")
}

// listRoot lists topics and consumer groups as siblings: a group can span many topics, so nesting would
// misrepresent it.
func listRoot(ctx context.Context, adm *kadm.Client) ([]model.TreeNode, error) {
	topics, err := listTopics(ctx, adm)
	if err != nil {
		return nil, err
	}
	groups, err := listGroups(ctx, adm)
	if err != nil {
		return nil, err
	}
	return append(topics, groups...), nil
}

// listTopics uses kadm.TopicDetail.IsInternal, the broker's own answer.
func listTopics(ctx context.Context, adm *kadm.Client) ([]model.TreeNode, error) {
	meta, err := adm.Metadata(ctx)
	if err != nil {
		return nil, mapError(err)
	}
	meta.Topics.FilterInternal()
	nodes := make([]model.TreeNode, 0, len(meta.Topics))
	for _, t := range meta.Topics {
		count := len(t.Partitions)
		plural := "s"
		if count == 1 {
			plural = ""
		}
		detail := adapters.AbbreviateCount(int64(count)) + " partition" + plural
		nodes = append(nodes, model.TreeNode{
			Kind: "topic", Name: t.Topic,
			Path:        model.EncodePath([]model.PathSegment{{Kind: "topic", Name: t.Topic}}),
			HasChildren: false, // a topic's partitions live in the definition view
			Detail:      &detail,
		})
	}
	sort.Slice(nodes, func(i, j int) bool { return nodes[i].Name < nodes[j].Name })
	return nodes, nil
}

func listGroups(ctx context.Context, adm *kadm.Client) ([]model.TreeNode, error) {
	groups, err := adm.ListGroups(ctx)
	if err != nil {
		return nil, mapError(err)
	}
	nodes := make([]model.TreeNode, 0, len(groups))
	for _, g := range groups {
		if isInternalGroup(g.Group) {
			continue
		}
		nodes = append(nodes, model.TreeNode{
			Kind: "consumerGroup", Name: g.Group,
			Path:        model.EncodePath([]model.PathSegment{{Kind: "consumerGroup", Name: g.Group}}),
			HasChildren: false,
		})
	}
	sort.Slice(nodes, func(i, j int) bool { return nodes[i].Name < nodes[j].Name })
	return nodes, nil
}

// listPartitions is re-fetched each time StreamView.vue's partition filter popover opens.
func listPartitions(ctx context.Context, adm *kadm.Client, topic string) ([]model.TreeNode, error) {
	meta, err := adm.Metadata(ctx, topic)
	if err != nil {
		return nil, mapError(err)
	}
	detail, ok := meta.Topics[topic]
	if !ok || detail.Err != nil {
		return []model.TreeNode{}, nil
	}
	partitions := detail.Partitions.Sorted()
	nodes := make([]model.TreeNode, len(partitions))
	for i, p := range partitions {
		name := strconv.FormatInt(int64(p.Partition), 10)
		nodes[i] = model.TreeNode{
			Kind: "partition", Name: name,
			Path: model.EncodePath([]model.PathSegment{
				{Kind: "topic", Name: topic}, {Kind: "partition", Name: name},
			}),
			HasChildren: false,
		}
	}
	return nodes, nil
}
