package sqs

import (
	"bytes"
	"context"
	"encoding/json"
	"sort"
	"time"

	"github.com/aws/aws-sdk-go-v2/aws"
	"github.com/aws/aws-sdk-go-v2/service/sqs"
	"github.com/aws/aws-sdk-go-v2/service/sqs/types"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/packages/theme/src/i18n"
)

// jsonAttributes names attributes whose values are JSON policy documents; only these are pretty-printed, so an ARN or timestamp stays plain.
var jsonAttributes = map[string]bool{"RedrivePolicy": true, "Policy": true, "RedriveAllowPolicy": true}

func formatAttributeValue(name, value string) string {
	if !jsonAttributes[name] {
		return value
	}
	var buf bytes.Buffer
	if err := json.Indent(&buf, []byte(value), "", "  "); err != nil {
		return value // swallow a parse failure back to the raw string
	}
	return buf.String()
}

// buildQueueDefinition: a queue is its attributes; one GetQueueAttributes(All) call, no message read.
func buildQueueDefinition(ctx context.Context, client *sqs.Client, queueURL, name string) (model.ObjectDefinition, error) {
	result, err := client.GetQueueAttributes(ctx, &sqs.GetQueueAttributesInput{
		QueueUrl:       aws.String(queueURL),
		AttributeNames: []types.QueueAttributeName{types.QueueAttributeNameAll},
	})
	if err != nil {
		return model.ObjectDefinition{}, mapError(err)
	}
	attributes := result.Attributes

	names := make([]string, 0, len(attributes))
	for n := range attributes {
		names = append(names, n)
	}
	sort.Strings(names)

	rows := make([]model.DefinitionSectionRow, len(names))
	for i, n := range names {
		rows[i] = model.DefinitionSectionRow{Name: n, Value: formatAttributeValue(n, attributes[n]), Detail: nil}
	}

	// json.MarshalIndent of a map[string]string sorts keys, so statement text is key-sorted rather than in insertion order.
	statementBytes, err := json.MarshalIndent(attributes, "", "  ")
	if err != nil {
		return model.ObjectDefinition{}, mapError(err)
	}

	return model.ObjectDefinition{
		Path:           model.EncodePath([]model.PathSegment{{Kind: "queue", Name: name}}),
		Kind:           "queue",
		QualifiedName:  name,
		Language:       "json",
		Statements:     []string{string(statementBytes)},
		Origin:         "server",
		Notes:          []string{},
		Constraints:    []model.ConstraintMeta{},
		DocumentSchema: nil,
		Sections:       []model.DefinitionSection{{Title: i18n.T("backend.definition.section.attributes.title", nil), Rows: rows}},
		GeneratedAt:    time.Now().UTC().Format(time.RFC3339Nano),
	}, nil
}
