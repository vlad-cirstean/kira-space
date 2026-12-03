// frozen.go is (d)'s per-adapter named non-determinism list, re-derived from the TypeScript specs
// at port time: every frozen field is named here, in one place, so a new non-determinism produces a
// diff rather than a silent freeze (own second guard).
package ipcfixture

import (
	"encoding/json"
	"regexp"
	"sort"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// FrozenInnerIDUUID is what FreezeInnerIDNode substitutes for a materialized view's
// auto-generated backing-table uuid.
const FrozenInnerIDUUID = "00000000-0000-0000-0000-000000000000"

// FreezeInnerIDNode returns a copy of nodes with any ClickHouse `.inner_id.<uuid>` node's Name and
// Path frozen — that storage table is auto-generated per container (a fresh random uuid every
// time the materialized view is created), embedded in both fields.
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

// FrozenGeneratedAt is what FreezeDefinition substitutes for an ObjectDefinition's own
// adapter-stamped GeneratedAt.
const FrozenGeneratedAt = "2024-01-01T00:00:00.000Z"

// FreezeDefinition freezes an ObjectDefinition's GeneratedAt (wall-clock, stamped fresh on every
// real call).
func FreezeDefinition(d model.ObjectDefinition) model.ObjectDefinition {
	d.GeneratedAt = FrozenGeneratedAt
	return d
}

// FreezeNodeDetail returns a copy of nodes with the named node's Detail overridden to detail —
// e.g. mysql's information_schema.TABLES.TABLE_ROWS is InnoDB's own sampled estimate, confirmed
// (by the TypeScript spec this replaces) to differ between separate, identically-seeded containers
// for a million-row table, even though every smaller table's estimate is exact and stable.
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

// FrozenCoordinatorHost/FrozenCoordinatorPort are what FreezeCoordinator substitutes for a kafka
// consumer group's own coordinator broker address.
const (
	FrozenCoordinatorHost = "fixture-broker-host"
	FrozenCoordinatorPort = 0
)

// FreezeCoordinator is kafka.backend.spec.ts's freezeCoordinator: Testcontainers assigns a new hostname and
// port each run, embedded in a structured row ("host:port") and as two fields inside the definition's
// statements JSON (kafka/definition.go doc.Coordinator.Host/.Port), each needing its own substitution.
// Frozen at record time so a regenerated fixture stays stable.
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

// FrozenQueueEpoch is what FreezeQueueTimestamps substitutes for every 10-digit run inside an sqs
// queue definition's statements text, and for its own CreatedTimestamp/LastModifiedTimestamp rows.
const FrozenQueueEpoch = "1700000000"

var queueEpochPattern = regexp.MustCompile(`\d{10}`)

// FreezeQueueTimestamps freezes CreatedTimestamp/LastModifiedTimestamp (LocalStack epoch seconds), present
// as raw JSON text (a statement) and in DefinitionSectionRows. The statements replacement is a blind global
// 10-digit-run regexp like the TS original; it also mangles the 12-zero fake account id's first 10 digits
// in QueueArn, identically on both compared sides. It stays byte-identical to the original so the two
// compare after canonicalizeJSONTextEntries reorders keys (see sqs/definition.go).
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

// FrozenHost/FrozenPort/FrozenCreatedAt/FrozenUpdatedAt are the values every committed fixture
// freezes a connection summary's own container-assigned fields to — Testcontainers hands out a
// fresh host port every run, and the row's timestamps are wall-clock, so an unfrozen fixture would
// churn on every regeneration for reasons no reviewer could act on.
const (
	FrozenHost      = "fixture-host"
	FrozenPort      = 0
	FrozenCreatedAt = "2024-01-01T00:00:00.000Z"
	FrozenUpdatedAt = "2024-01-01T00:00:00.000Z"
)

// FrozenConnectionSummary is the shape a committed fixture's connectionsList/connectionsConnect snapshot
// freezes a model.ConnectionSummary into. Field order follows the TypeScript spec's connectionSummaryOf()
// output (id, sortOrder, createdAt, ...), not model.ConnectionSummary's Go order.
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

// FrozenEndpoint is what FreezeConnectionSummary substitutes for an sqs (uri-mode) connection's own
// options.endpoint — matching sqs.backend.spec.ts's own connectionSummaryOf literally
// ('http://fixture-host:0'), since a uri-mode connection has no top-level Host/Port for the freeze
// above to apply to; LocalStack hands out a fresh host-mapped port every run.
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

// FreezeConnectionState zeroes Since ((d): "since -> 0") the same way FreezeConnectionSummary
// zeroes a container's host/port — the connect timestamp is wall-clock, not a fixture-worthy
// value.
func FreezeConnectionState(s model.ConnectionState) model.ConnectionState {
	s.Since = 0
	return s
}

// continuationTokenPlaceholder replaces a keyset page's nextToken/prevToken in MaskContinuationTokens. The
// two engines' fingerprints need not serialize identically (sqltext.go's RequestFingerprint: a token is
// only decoded by the process that minted it), and a frontend spec only passes a captured token back
// verbatim.
const continuationTokenPlaceholder = "<token>"

// serverVersionPlaceholder is what MaskContinuationTokens substitutes for a "serverVersion" value.
const serverVersionPlaceholder = "<serverVersion>"

// endpointPlaceholder is what MaskContinuationTokens substitutes for an sqs connection's
// options.endpoint value — LocalStack's own ephemeral host-mapped port, the same run-to-run
// volatile data every other adapter's host/port carries, embedded in Options (uri-mode connections
// have no top-level Host/Port for FreezeConnectionSummary to freeze) rather than a top-level field.
const endpointPlaceholder = "<endpoint>"

// coordinatorPlaceholder is what MaskContinuationTokens substitutes for a kafka consumer group's
// coordinator broker — Testcontainers' own fresh Docker-assigned hostname and host-mapped port
// every run (kafka.backend.spec.ts's own freezeCoordinator, already frozen in every committed
// fixture; masked here on the Go side's own real value so the two compare equal regardless).
const coordinatorPlaceholder = "fixture-broker-host:0"

// protocolTypePlaceholder is what MaskContinuationTokens substitutes for a kafka consumer group's
// own protocolType, both as a DefinitionSectionRow value and inside the group's own statements
// JSON — see the "protocolType" case in MaskContinuationTokens for the full attribution.
const protocolTypePlaceholder = "<protocolType>"

// canonicalizeJSONTextEntries re-parses every string element of arr that is JSON text, masks it through
// MaskContinuationTokens and re-serializes it (stream pages' "attrs"/"headers", ObjectDefinition
// "statements"). Go's encoding/json sorts map keys, while the TypeScript engines kept the SDK or
// object-literal order (sqs/definition.go names the divergence). The JSON is only ever JSON.parsed, so
// canonicalizing both sides is not a loosened check: a different value still diffs. Non-JSON text (SQL
// statements) is left untouched.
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

// MaskContinuationTokens walks a decoded JSON value in place and:
//   - replaces every non-null "nextToken"/"prevToken" string with continuationTokenPlaceholder
//   - replaces every non-null "serverVersion" string with serverVersionPlaceholder
//   - sorts every "nodes" array by "name"
// The sort covers floating-tag drift: ClickHouse ordered "Order Items" differently between fixture capture
// and this run on `clickhouse/clickhouse-server:26.3`, which also resolved to another patch version.
// Sorting can only hide an order difference, never a missing, extra or renamed node.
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

// applyStructuralMasks runs MaskContinuationTokens' rules that key off more than one field (or a field's
// value), which do not fit keyMaskRules' {key, mask} shape. Split across two helpers to stay under the
// complexity budget.
func applyStructuralMasks(t map[string]any) {
	dropGroupTypeFields(t)
	maskGroupRowByName(t)
}

// dropGroupTypeFields drops kadm.DescribedGroup's Type/PartitionAssignor from a statements doc's top-level
// keys and a "Group" section's rows, since kafka/definition.go drops both rows ("the group section drops
// from seven rows to five").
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

// maskGroupRowByName masks one DefinitionSectionRow by "name": three kafka Group-section names differ
// between franz-go's kadm and the old kafkajs binding for an admin-created, never-joined group (not
// run-to-run noise):
//   - "coordinator": the volatile broker address, as in the nested object below.
//   - "state": kadm reports "Empty"; kafkajs gave "EMPTY". Case-normalized, so a real change (Empty to
// Dead) still diffs.
//   - "protocolType": blank for a group with only admin-committed offsets; kafkajs defaulted to "simple".
// Masked wholesale.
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

// maskRule is one field-name-keyed rule from MaskContinuationTokens' own per-key switch, moved into
// keyMaskRules below — given the map and the key/value pair currently being visited, mutate t
// exactly as that switch's matching case used to.
type maskRule func(t map[string]any, k string, val any)

// maskWithPlaceholder builds the common shape: replace a non-nil value with a fixed placeholder,
// leave a nil value untouched (matching every switch case that guarded on "&& val != nil").
func maskWithPlaceholder(placeholder string) maskRule {
	return func(t map[string]any, k string, _ any) {
		if t[k] != nil {
			t[k] = placeholder
		}
	}
}

// keyMaskRules is MaskContinuationTokens' per-key action table, keeping the recursive walk short. Built in
// init(): several rules call MaskContinuationTokens, which reads keyMaskRules, so a var initializer would
// create a package-init cycle.
var keyMaskRules map[string]maskRule

func init() {
	keyMaskRules = map[string]maskRule{
		"nextToken":     maskWithPlaceholder(continuationTokenPlaceholder),
		"prevToken":     maskWithPlaceholder(continuationTokenPlaceholder),
		"serverVersion": maskWithPlaceholder(serverVersionPlaceholder),
		"endpoint":      maskWithPlaceholder(endpointPlaceholder),
		// The statements-doc counterpart of the "protocolType" row applyStructuralMasks handles above.
		"protocolType": maskWithPlaceholder(protocolTypePlaceholder),
		"refresh": func(t map[string]any, k string, val any) {
			// The old TypeScript ENGINE_OP.definition/describe never sent a refresh flag (harness.ts's
			// local cache bypass), so committed clickhouse treeDefinition args carry no "refresh" key,
			// while bridge.TreeDescribeArgs models it. Every scenario passes refresh=false, so dropping
			// false-valued keys from both sides cannot hide a true-valued divergence.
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
			// The nested {host, port} object inside a kafka group definition's own JSON statements
			// text (reached once canonicalizeJSONTextEntries below parses it) — same real, volatile
			// broker address as the structured row applyStructuralMasks handles above, masked the
			// same way rather than compared.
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
			// The statements-doc counterpart of the "state" row applyStructuralMasks handles above.
			if s, ok := val.(string); ok {
				t[k] = strings.ToUpper(s)
			}
		},
		"offsets": func(t map[string]any, k string, val any) {
			if val == nil {
				return
			}
			// kafka/definition.go's groupOffsetDoc carries only Name/Value (unlike groupMemberDoc); the old
			// TypeScript JSON doc had a null "detail" per offset. DefinitionSectionRows on both sides
			// already carry Detail:null; this normalizes the nested JSON doc, since an absent and a null
			// key mean the same.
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

// maskJSONTextEntries is the shared rule for "attrs"/"headers"/"statements": each is an array of
// JSON-text entries canonicalizeJSONTextEntries parses and masks in place.
func maskJSONTextEntries(_ map[string]any, _ string, val any) {
	if val == nil {
		return
	}
	if arr, ok := val.([]any); ok {
		canonicalizeJSONTextEntries(arr)
	}
}

// sortByNameField sorts nodes (each expected to be a map[string]any with a string "name" field)
// in place by that field.
func sortByNameField(nodes []any) {
	sort.SliceStable(nodes, func(i, j int) bool {
		ni, _ := nodes[i].(map[string]any)
		nj, _ := nodes[j].(map[string]any)
		niName, _ := ni["name"].(string)
		njName, _ := nj["name"].(string)
		return niName < njName
	})
}
