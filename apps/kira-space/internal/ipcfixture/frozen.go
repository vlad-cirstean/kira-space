// frozen.go names every per-adapter non-deterministic field in one place, so a new non-determinism produces a
// diff rather than a silent freeze.
package ipcfixture

import (
	"encoding/json"
	"regexp"
	"sort"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// FrozenInnerIDUUID replaces a materialized view's auto-generated backing-table uuid.
const FrozenInnerIDUUID = "00000000-0000-0000-0000-000000000000"

// FreezeInnerIDNode returns a copy of nodes with any ClickHouse `.inner_id.<uuid>` node's Name and Path frozen: the uuid is random per container.
func FreezeInnerIDNode(nodes []model.TreeNode, parentPath string) []model.TreeNode {
	frozenName := ".inner_id." + FrozenInnerIDUUID
	out := make([]model.TreeNode, len(nodes))
	for i, n := range nodes {
		if len(n.Name) > len(".inner_id.") && n.Name[:len(".inner_id.")] == ".inner_id." {
			n.Name = frozenName
			n.Path = parentPath + "/table:" + frozenName
		}
		out[i] = n
	}
	return out
}

// FrozenGeneratedAt replaces an ObjectDefinition's adapter-stamped GeneratedAt.
const FrozenGeneratedAt = "2024-01-01T00:00:00.000Z"

// FreezeDefinition freezes GeneratedAt, which is wall-clock on every real call.
func FreezeDefinition(d model.ObjectDefinition) model.ObjectDefinition {
	d.GeneratedAt = FrozenGeneratedAt
	return d
}

// FreezeNodeDetail returns a copy of nodes with the named node's Detail overridden: mysql's information_schema
// TABLE_ROWS estimate differs between identically seeded containers for a million-row table.
func FreezeNodeDetail(nodes []model.TreeNode, name, detail string) []model.TreeNode {
	out := make([]model.TreeNode, len(nodes))
	for i, n := range nodes {
		if n.Name == name {
			n.Detail = &detail
		}
		out[i] = n
	}
	return out
}

// FrozenCoordinatorHost and FrozenCoordinatorPort replace a kafka consumer group's coordinator broker address.
const (
	FrozenCoordinatorHost = "fixture-broker-host"
	FrozenCoordinatorPort = 0
)

// FreezeCoordinator freezes the coordinator broker address (host:port in a row, Host/Port inside the definition's
// statements JSON): Testcontainers assigns a new one each run.
func FreezeCoordinator(d model.ObjectDefinition) model.ObjectDefinition {
	sections := make([]model.DefinitionSection, len(d.Sections))
	for i, sec := range d.Sections {
		rows := make([]model.DefinitionSectionRow, len(sec.Rows))
		for j, row := range sec.Rows {
			if row.Name == "coordinator" {
				row.Value = coordinatorPlaceholder
			}
			rows[j] = row
		}
		sections[i] = model.DefinitionSection{Title: sec.Title, Rows: rows}
	}
	statements := make([]string, len(d.Statements))
	for i, s := range d.Statements {
		var doc map[string]any
		if err := json.Unmarshal([]byte(s), &doc); err != nil {
			statements[i] = s
			continue
		}
		if _, hasCoordinator := doc["coordinator"]; hasCoordinator {
			doc["coordinator"] = map[string]any{"host": FrozenCoordinatorHost, "port": FrozenCoordinatorPort}
		}
		b, err := json.MarshalIndent(doc, "", "  ")
		if err != nil {
			statements[i] = s
			continue
		}
		statements[i] = string(b)
	}
	d.Sections = sections
	d.Statements = statements
	return d
}

// FrozenQueueEpoch replaces every 10-digit run in an sqs queue definition's statements and its timestamp rows.
const FrozenQueueEpoch = "1700000000"

var queueEpochPattern = regexp.MustCompile(`\d{10}`)

// FreezeQueueTimestamps freezes CreatedTimestamp/LastModifiedTimestamp (LocalStack epoch seconds) in JSON text and rows.
// The statements replacement is a blind 10-digit-run regexp that also hits the fake account id in QueueArn, identically on both sides; keep it blind.
func FreezeQueueTimestamps(def model.ObjectDefinition) model.ObjectDefinition {
	statements := make([]string, len(def.Statements))
	for i, s := range def.Statements {
		statements[i] = queueEpochPattern.ReplaceAllString(s, FrozenQueueEpoch)
	}
	sections := make([]model.DefinitionSection, len(def.Sections))
	for i, sec := range def.Sections {
		rows := make([]model.DefinitionSectionRow, len(sec.Rows))
		for j, row := range sec.Rows {
			if row.Name == "CreatedTimestamp" || row.Name == "LastModifiedTimestamp" {
				row.Value = FrozenQueueEpoch
			}
			rows[j] = row
		}
		sections[i] = model.DefinitionSection{Title: sec.Title, Rows: rows}
	}
	def.Statements = statements
	def.Sections = sections
	return def
}

// FrozenHost, FrozenPort, FrozenCreatedAt and FrozenUpdatedAt are what committed fixtures freeze a connection
// summary's container-assigned fields to: the host port and timestamps change every run.
const (
	FrozenHost      = "fixture-host"
	FrozenPort      = 0
	FrozenCreatedAt = "2024-01-01T00:00:00.000Z"
	FrozenUpdatedAt = "2024-01-01T00:00:00.000Z"
)

// FrozenConnectionSummary is the shape a fixture's connectionsList/connectionsConnect snapshot freezes a
// model.ConnectionSummary into, in the TypeScript spec's connectionSummaryOf() field order.
type FrozenConnectionSummary struct {
	ID                string         `json:"id"`
	SortOrder         int            `json:"sortOrder"`
	CreatedAt         string         `json:"createdAt"`
	UpdatedAt         string         `json:"updatedAt"`
	Name              string         `json:"name"`
	Kind              string         `json:"kind"`
	Color             string         `json:"color"`
	Mode              string         `json:"mode"`
	ReadOnly          bool           `json:"readOnly"`
	Host              *string        `json:"host"`
	Port              *int           `json:"port"`
	Database          *string        `json:"database"`
	Username          *string        `json:"username"`
	URI               *string        `json:"uri"`
	Options           map[string]any `json:"options"`
	Preconnect        *string        `json:"preconnect"`
	PreconnectSidecar bool           `json:"preconnectSidecar"`
}

// FrozenEndpoint replaces an sqs (uri-mode) connection's options.endpoint, as sqs.backend.spec.ts does: such a
// connection has no top-level Host/Port to freeze, and LocalStack's port changes every run.
const FrozenEndpoint = "http://fixture-host:0"

// FreezeConnectionSummary applies the frozen fields above to a real model.ConnectionSummary.
func FreezeConnectionSummary(s model.ConnectionSummary) FrozenConnectionSummary {
	host := FrozenHost
	port := FrozenPort
	options := s.Options
	if options == nil {
		options = map[string]any{}
	}
	if _, hasEndpoint := options["endpoint"]; hasEndpoint {
		frozenOptions := make(map[string]any, len(options))
		for k, v := range options {
			frozenOptions[k] = v
		}
		frozenOptions["endpoint"] = FrozenEndpoint
		options = frozenOptions
	}
	return FrozenConnectionSummary{
		ID: s.ID, SortOrder: s.SortOrder, CreatedAt: FrozenCreatedAt, UpdatedAt: FrozenUpdatedAt,
		Name: s.Name, Kind: s.Kind, Color: s.Color, Mode: s.Mode, ReadOnly: s.ReadOnly,
		Host: &host, Port: &port, Database: s.Database, Username: s.Username, URI: s.URI,
		Options: options, Preconnect: s.Preconnect, PreconnectSidecar: s.PreconnectSidecar,
	}
}

// FreezeConnectionState zeroes Since: the connect timestamp is wall-clock.
func FreezeConnectionState(s model.ConnectionState) model.ConnectionState {
	s.Since = 0
	return s
}

// continuationTokenPlaceholder replaces a keyset page's nextToken/prevToken: a token is only decoded by the process
// that minted it, so engines need not serialize fingerprints identically, and a frontend spec passes a captured token back verbatim.
const continuationTokenPlaceholder = "<token>"

// serverVersionPlaceholder replaces a "serverVersion" value.
const serverVersionPlaceholder = "<serverVersion>"

// endpointPlaceholder replaces an sqs connection's options.endpoint: LocalStack's ephemeral host-mapped port sits in Options, not a top-level Host/Port.
const endpointPlaceholder = "<endpoint>"

// coordinatorPlaceholder replaces a kafka consumer group's coordinator broker, a fresh Testcontainers host and port
// every run; masked on the Go side's real value so both sides compare equal.
const coordinatorPlaceholder = "fixture-broker-host:0"

// protocolTypePlaceholder replaces a kafka consumer group's protocolType, as a row value and inside the statements JSON.
const protocolTypePlaceholder = "<protocolType>"

// canonicalizeJSONTextEntries re-parses each JSON-text string of arr, masks it and re-serializes it with sorted keys
// (the TypeScript engines kept SDK order). Both sides canonicalize, so a different value still diffs; SQL text is untouched.
func canonicalizeJSONTextEntries(arr []any) {
	for i, item := range arr {
		s, ok := item.(string)
		if !ok {
			continue
		}
		var parsed any
		if err := json.Unmarshal([]byte(s), &parsed); err != nil {
			continue
		}
		MaskContinuationTokens(parsed)
		b, err := json.Marshal(parsed)
		if err != nil {
			continue
		}
		arr[i] = string(b)
	}
}

// MaskContinuationTokens walks a decoded JSON value in place: token and serverVersion strings become placeholders, "nodes" arrays sort by "name".
// The sort absorbs floating-tag drift (ClickHouse reordered "Order Items"); it hides only an order difference, never a missing, extra or renamed node.
func MaskContinuationTokens(v any) {
	switch t := v.(type) {
	case map[string]any:
		applyStructuralMasks(t)
		for k, val := range t {
			if rule, ok := keyMaskRules[k]; ok {
				rule(t, k, val)
				continue
			}
			MaskContinuationTokens(val)
		}
	case []any:
		for _, item := range t {
			MaskContinuationTokens(item)
		}
	}
}

// applyStructuralMasks runs the rules that key off more than one field or a value, which do not fit keyMaskRules'
// {key, mask} shape; split from dropGroupTypeFields for the complexity budget.
func applyStructuralMasks(t map[string]any) {
	dropGroupTypeFields(t)
	maskGroupRowByName(t)
}

// dropGroupTypeFields drops kadm.DescribedGroup's Type/PartitionAssignor from a statements doc and a "Group" section's rows, as kafka/definition.go does.
func dropGroupTypeFields(t map[string]any) {
	if _, hasCoordinator := t["coordinator"]; hasCoordinator {
		if _, hasState := t["state"]; hasState {
			delete(t, "type")
			delete(t, "partitionAssignor")
		}
	}
	if title, _ := t["title"].(string); title == "Group" {
		if rows, ok := t["rows"].([]any); ok {
			kept := rows[:0]
			for _, r := range rows {
				if rm, ok := r.(map[string]any); ok {
					if name, _ := rm["name"].(string); name == "type" || name == "partitionAssignor" {
						continue
					}
				}
				kept = append(kept, r)
			}
			t["rows"] = kept
		}
	}
}

// maskGroupRowByName masks one DefinitionSectionRow by "name": three kafka Group-section names differ between
// franz-go's kadm and the old kafkajs binding for an admin-created, never-joined group (not run-to-run noise).
// "coordinator" is the volatile broker address; "state" is case-normalized (kadm "Empty", kafkajs "EMPTY"), so a real
// change still diffs; "protocolType" is blank here and "simple" in kafkajs, masked wholesale.
func maskGroupRowByName(t map[string]any) {
	name, _ := t["name"].(string)
	if name == "" {
		return
	}
	switch name {
	case "coordinator":
		if _, hasValue := t["value"]; hasValue {
			t["value"] = coordinatorPlaceholder
		}
	case "state":
		if s, ok := t["value"].(string); ok {
			t["value"] = strings.ToUpper(s)
		}
	case "protocolType":
		if _, hasValue := t["value"]; hasValue {
			t["value"] = protocolTypePlaceholder
		}
	}
}

// maskRule is one per-key rule of keyMaskRules: given the map and the visited key and value, it mutates t.
type maskRule func(t map[string]any, k string, val any)

// maskWithPlaceholder builds the common rule: replace a non-nil value with a fixed placeholder, leave nil untouched.
func maskWithPlaceholder(placeholder string) maskRule {
	return func(t map[string]any, k string, _ any) {
		if t[k] != nil {
			t[k] = placeholder
		}
	}
}

// keyMaskRules is MaskContinuationTokens' per-key action table. Built in init(): several rules call
// MaskContinuationTokens, which reads keyMaskRules, so a var initializer would create a package-init cycle.
var keyMaskRules map[string]maskRule

func init() {
	keyMaskRules = map[string]maskRule{
		"nextToken":     maskWithPlaceholder(continuationTokenPlaceholder),
		"prevToken":     maskWithPlaceholder(continuationTokenPlaceholder),
		"serverVersion": maskWithPlaceholder(serverVersionPlaceholder),
		"endpoint":      maskWithPlaceholder(endpointPlaceholder),
		// Statements-doc counterpart of the "protocolType" row.
		"protocolType": maskWithPlaceholder(protocolTypePlaceholder),
		"refresh": func(t map[string]any, k string, val any) {
			// The old TypeScript ENGINE_OP.definition/describe never sent a refresh flag, so committed clickhouse treeDefinition
			// args carry no "refresh" key while bridge.TreeDescribeArgs models it. Every scenario passes refresh=false, so dropping false-valued keys hides no divergence.
			if val == false {
				delete(t, k)
				return
			}
			MaskContinuationTokens(val)
		},
		"coordinator": func(t map[string]any, k string, val any) {
			if val == nil {
				return
			}
			// The nested {host, port} object inside a kafka group's JSON statements text (parsed by
			// canonicalizeJSONTextEntries): the same volatile broker address as the structured row, masked the same way.
			if _, ok := val.(map[string]any); ok {
				t[k] = map[string]any{"host": "fixture-broker-host", "port": float64(0)}
				return
			}
			MaskContinuationTokens(val)
		},
		"state": func(t map[string]any, k string, val any) {
			if val == nil {
				return
			}
			// Statements-doc counterpart of the "state" row.
			if s, ok := val.(string); ok {
				t[k] = strings.ToUpper(s)
			}
		},
		"offsets": func(t map[string]any, k string, val any) {
			if val == nil {
				return
			}
			// kafka/definition.go's groupOffsetDoc carries only Name/Value; the old TypeScript JSON doc had a null "detail"
			// per offset. This normalizes the nested doc, since an absent and a null key mean the same.
			if arr, ok := val.([]any); ok {
				for _, item := range arr {
					if m, ok := item.(map[string]any); ok {
						if _, hasDetail := m["detail"]; !hasDetail {
							m["detail"] = nil
						}
					}
				}
			}
			MaskContinuationTokens(val)
		},
		"attrs":      maskJSONTextEntries,
		"headers":    maskJSONTextEntries,
		"statements": maskJSONTextEntries,
		"nodes": func(t map[string]any, k string, val any) {
			MaskContinuationTokens(val)
			if nodes, ok := val.([]any); ok {
				sortByNameField(nodes)
			}
		},
	}
}

// maskJSONTextEntries is the shared rule for "attrs", "headers" and "statements": JSON-text entry arrays masked in place.
func maskJSONTextEntries(_ map[string]any, _ string, val any) {
	if val == nil {
		return
	}
	if arr, ok := val.([]any); ok {
		canonicalizeJSONTextEntries(arr)
	}
}

// sortByNameField sorts nodes (maps with a string "name") in place by that field.
func sortByNameField(nodes []any) {
	sort.SliceStable(nodes, func(i, j int) bool {
		ni, _ := nodes[i].(map[string]any)
		nj, _ := nodes[j].(map[string]any)
		niName, _ := ni["name"].(string)
		njName, _ := nj["name"].(string)
		return niName < njName
	})
}
