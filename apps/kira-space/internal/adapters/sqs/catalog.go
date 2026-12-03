package sqs

import (
	"context"
	"fmt"
	"sort"
	"strings"

	"github.com/aws/aws-sdk-go-v2/aws"
	"github.com/aws/aws-sdk-go-v2/service/sqs"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

const pageLimit = 1000 // ListQueues's own max MaxResults per call

// queueListing is the queue names plus their name-to-URL map.
type queueListing struct {
	nodes     []model.TreeNode
	urlByName map[string]string
}

// listQueues hands back the name-to-URL map it already has while paging, so adapter.go can cache it.
func listQueues(ctx context.Context, client *sqs.Client) (queueListing, error) {
	nodes := []model.TreeNode{}
	urlByName := map[string]string{}
	var nextToken *string
	for {
		result, err := client.ListQueues(ctx, &sqs.ListQueuesInput{MaxResults: aws.Int32(pageLimit), NextToken: nextToken})
		if err != nil {
			return queueListing{}, mapError(err)
		}
		for _, url := range result.QueueUrls {
			name := url
			if i := strings.LastIndexByte(url, '/'); i >= 0 {
				name = url[i+1:]
			}
			urlByName[name] = url
			nodes = append(nodes, model.TreeNode{
				Kind: "queue", Name: name, Path: model.EncodePath([]model.PathSegment{{Kind: "queue", Name: name}}),
				HasChildren: false,
			})
		}
		nextToken = result.NextToken
		if nextToken == nil {
			break
		}
	}
	sort.Slice(nodes, func(i, j int) bool { return nodes[i].Name < nodes[j].Name })
	return queueListing{nodes: nodes, urlByName: urlByName}, nil
}

// resolveQueueURL resolves a queue's leaf name back to its URL via one GetQueueUrl call.
func resolveQueueURL(ctx context.Context, client *sqs.Client, name string) (string, error) {
	result, err := client.GetQueueUrl(ctx, &sqs.GetQueueUrlInput{QueueName: aws.String(name)})
	if err != nil {
		return "", mapError(err)
	}
	if result.QueueUrl == nil {
		return "", mapError(fmt.Errorf("queue not found: %s", name))
	}
	return *result.QueueUrl, nil
}
