package bridge

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/appevent"
)

// Studio channels; strings Space reuses with another payload carry a "studio:" prefix.
const (
	ChannelNewConnection  = "kira:menu:newConnection"
	ChannelNewRequest     = "kira:menu:newRequest"
	ChannelImportPostman  = "kira:menu:importPostman"
	ChannelImportDataGrip = "kira:menu:importDataGrip"
	ChannelViewRefresh    = "kira:menu:viewRefresh"
	ChannelViewRun        = "kira:menu:viewRun"
	ChannelViewRunAll     = "kira:menu:viewRunAll"
	ChannelViewFormat     = "kira:menu:viewFormat"

	ChannelConnectionState     = "kira:connection:state"
	ChannelMetadataInvalidated = "kira:connection:metadataInvalidated"
	ChannelConnectionsChanged  = "kira:connections:changed"
	// ChannelConnectionConfigChanged is payload-free: a connection file, the problem set or a
	// secret changed.
	ChannelConnectionConfigChanged = "kira:connectionConfig:changed"
	// ChannelConnectionFiltersChanged carries {connectionId, visibility} of a file-changed left
	// panel.
	ChannelConnectionFiltersChanged = "kira:connection:filtersChanged"
	ChannelSchemaChanged            = "kira:schema:changed"
	// ChannelGrpcCall is a server-streaming call's coalesced message batches, sent with EmitTo to
	// one window.
	ChannelGrpcCall = "kira:grpc:call"
	// ChannelMaskRulesChanged carries a connection's rule set after Upsert, Remove or
	// RegenerateKey.
	ChannelMaskRulesChanged = "kira:maskRules:changed"
	// ChannelApiDataChanged carries the scopes an API-client mutation touched, so windows
	// invalidate those query keys.
	ChannelApiDataChanged = "kira:api:dataChanged"
	// ChannelEnvironmentsChanged carries what an environment mutation touched, in
	// ChannelApiDataChanged's payload shape.
	ChannelEnvironmentsChanged = "kira:environments:changed"
	// ChannelSavedQueriesChanged fires after every saved query write.
	ChannelSavedQueriesChanged = "kira:savedQueries:changed"
	// ChannelFilterHistoryChanged fires after QueriesService.HistoryRecord.
	ChannelFilterHistoryChanged = "kira:filterHistory:changed"
)

// ChannelEngineState is declared but never emitted.
const ChannelEngineState = "kira:engine:state"

// DbSources are the Studio push producers left as seams; metrics and approvals attach once
// through Events.
type DbSources struct {
	Connections interface {
		OnStateChange(func(model.ConnectionState)) func()
		OnMetadataInvalidated(func(string)) func()
		OnListChanged(func([]model.ConnectionSummary)) func()
	}
}

// AttachDb subscribes to every producer in s and returns one detach; detach it first in quit
// teardown.
func AttachDb(out appevent.Emitter, s DbSources) (detach func()) {
	unsubState := s.Connections.OnStateChange(func(st model.ConnectionState) {
		out.Emit(ChannelConnectionState, st)
	})
	unsubInvalidated := s.Connections.OnMetadataInvalidated(func(connectionID string) {
		out.Emit(ChannelMetadataInvalidated, connectionID)
	})
	unsubList := s.Connections.OnListChanged(func(list []model.ConnectionSummary) {
		out.Emit(ChannelConnectionsChanged, list)
	})
	return func() {
		unsubState()
		unsubInvalidated()
		unsubList()
	}
}

// ChannelRow is one push channel of the block. Payload is a zero value of the emitted type.
type ChannelRow struct {
	Name    string
	Payload any
}

// DbAuditEvent is the payload of door.ChannelDbAudit: the task whose trail changed.
type DbAuditEvent struct {
	TaskID string `json:"taskId"`
}

// BlockChannels are the channels of door/out.Channels with their payload types.
var BlockChannels = []ChannelRow{
	{ChannelConnectionState, model.ConnectionState{}},
	{ChannelMetadataInvalidated, ""},
	{ChannelConnectionsChanged, []model.ConnectionSummary(nil)},
	{ChannelConnectionConfigChanged, ConnectionConfigChangedEvent{}},
	{ChannelConnectionFiltersChanged, ConnectionFiltersChangedEvent{}},
	{ChannelSchemaChanged, model.ConnectionDDL{}},
	{ChannelGrpcCall, GrpcCallEvent{}},
	{ChannelMaskRulesChanged, MaskRulesChangedEvent{}},
	{ChannelApiDataChanged, ApiDataChanged{}},
	{ChannelEnvironmentsChanged, ApiDataChanged{}},
	{ChannelSavedQueriesChanged, SavedQueriesChangedEvent{}},
	{ChannelFilterHistoryChanged, FilterHistoryChangedEvent{}},
	{ChannelKeptChanged, KeptChanged{}},
	{door.ChannelDbAudit, DbAuditEvent{}},
}
