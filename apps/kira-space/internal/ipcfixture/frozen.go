// frozen.go names every per-adapter non-deterministic field in one place, so new non-determinism
// diffs instead of silently freezing.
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

// FreezeInnerIDNode freezes the Name and Path of a ClickHouse `.inner_id.<uuid>` node: the uuid is
// random per container.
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

// FreezeNodeDetail overrides the named node's Detail: mysql's TABLE_ROWS estimate differs between
// identically seeded containers.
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

// address.
const (
	FrozenCoordinatorHost = "fixture-broker-host"
	FrozenCoordinatorPort = 0
)

// FreezeCoordinator freezes the coordinator broker address (row host:port, statements JSON
// Host/Port): Testcontainers assigns a new one per run.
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

// timestamp rows.
const FrozenQueueEpoch = "1700000000"

var queueEpochPattern = regexp.MustCompile(`\d{10}`)

// FreezeQueueTimestamps freezes LocalStack epoch timestamps in JSON text and rows; its regexp is
// blind on purpose, also hitting QueueArn's fake account id.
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

// FrozenHost, FrozenPort, FrozenCreatedAt and FrozenUpdatedAt freeze a connection summary's
// container-assigned fields, which change every run.
const (
	FrozenHost      = "fixture-host"
	FrozenPort      = 0
	FrozenCreatedAt = "2024-01-01T00:00:00.000Z"
	FrozenUpdatedAt = "2024-01-01T00:00:00.000Z"
)

// connectionSummaryOf()'s field order.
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

// FrozenEndpoint replaces an sqs (uri-mode) connection's options.endpoint: no top-level Host/Port
// exists to freeze, and LocalStack's port changes per run.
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

// continuationTokenPlaceholder replaces keyset nextToken/prevToken: only the minting process
// decodes a token, so engines need not serialize fingerprints identically.
const continuationTokenPlaceholder = "<token>"

// serverVersionPlaceholder replaces a "serverVersion" value.
const serverVersionPlaceholder = "<serverVersion>"

// sits in Options.
const endpointPlaceholder = "<endpoint>"

// coordinatorPlaceholder masks a kafka group's coordinator broker, new per run, on the Go side's
// real value so both sides compare equal.
const coordinatorPlaceholder = "fixture-broker-host:0"

const protocolTypePlaceholder = "<protocolType>"

// canonicalizeJSONTextEntries re-parses each JSON-text entry, masks it and re-serializes with
// sorted keys; both sides do, so a different value still diffs.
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

// MaskContinuationTokens masks token and serverVersion strings and sorts "nodes" by "name",
// absorbing floating-tag drift; order only, never a missing node.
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

// applyStructuralMasks runs rules keyed on several fields or a value, which do not fit
// keyMaskRules; split for the complexity budget.
func applyStructuralMasks(t map[string]any) {
	dropGroupTypeFields(t)
	maskGroupRowByName(t)
}

// "Group" rows.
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

// maskGroupRowByName masks kafka Group rows that differ between kadm and old kafkajs: "coordinator"
// is volatile, "state" case-normalized, "protocolType" masked.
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

type maskRule func(t map[string]any, k string, val any)

func maskWithPlaceholder(placeholder string) maskRule {
	return func(t map[string]any, k string, _ any) {
		if t[k] != nil {
			t[k] = placeholder
		}
	}
}

// keyMaskRules is MaskContinuationTokens' per-key action table, built in init(): rules call
// MaskContinuationTokens, so a var initializer would cycle.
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
			// The old engine never sent a refresh flag, so committed clickhouse args lack
			// "refresh"; scenarios pass false, so dropping false keys hides nothing.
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
			// The nested {host, port} in a kafka group's statements JSON is the volatile broker
			// address, masked like the row.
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
			// groupOffsetDoc carries only Name/Value while the old doc had a null "detail" per
			// offset; normalize, as absent and null mean the same.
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

// maskJSONTextEntries masks JSON-text entry arrays ("attrs", "headers", "statements") in place.
func maskJSONTextEntries(_ map[string]any, _ string, val any) {
	if val == nil {
		return
	}
	if arr, ok := val.([]any); ok {
		canonicalizeJSONTextEntries(arr)
	}
}

func sortByNameField(nodes []any) {
	sort.SliceStable(nodes, func(i, j int) bool {
		ni, _ := nodes[i].(map[string]any)
		nj, _ := nodes[j].(map[string]any)
		niName, _ := ni["name"].(string)
		njName, _ := nj["name"].(string)
		return niName < njName
	})
}
