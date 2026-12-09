package bridge

import (
	"sort"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/apifiles"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appcore"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/environments"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// ApiDataChange names one renderer cache a mutation made stale; ItemID is set only for
// savedRequest, Scope/OwnerID only for variables.
type ApiDataChange struct {
	Kind    string              `json:"kind"`
	ItemID  string              `json:"itemId,omitempty"`
	Scope   model.VariableScope `json:"scope,omitempty"`
	OwnerID string              `json:"ownerId,omitempty"`
}

const (
	ApiDataTree         = "tree"         // collections + items list (names, method/url summary, order)
	ApiDataSavedRequest = "savedRequest" // one item's saved HTTP or gRPC body
	ApiDataVariables    = "variables"    // one owner's variable rows
	ApiDataEnvironments = "environments" // environment list, including is_active; on the environments channel
	ApiDataConfig       = "config"       // the config files' status and the secret names
)

// ApiDataChanged is ChannelApiDataChanged's payload: every scope one mutation touched, so the
// renderer invalidates in one batch.
type ApiDataChanged struct {
	Changes []ApiDataChange `json:"changes"`
}

func emitApiData(e appcore.Emitter, changes ...ApiDataChange) {
	e.Emit(ChannelApiDataChanged, ApiDataChanged{Changes: changes})
}

// EmitApiChanges pushes what a config file load or write made stale, as one event.
func EmitApiChanges(e appcore.Emitter, ch apifiles.Changes) {
	var out []ApiDataChange
	if ch.Tree {
		out = append(out, treeChange())
	}
	if ch.Config {
		out = append(out, configChange())
	}
	ids := make([]string, 0, len(ch.Requests))
	for id := range ch.Requests {
		ids = append(ids, id)
	}
	sort.Strings(ids)
	for _, id := range ids {
		out = append(out, savedRequestChange(id))
	}
	owners := make([]string, 0, len(ch.Variables))
	for id := range ch.Variables {
		owners = append(owners, id)
	}
	sort.Strings(owners)
	for _, id := range owners {
		out = append(out, variablesChange(model.VariableScopeCollection, id))
	}
	if len(out) > 0 {
		emitApiData(e, out...)
	}
}

// emitEnvironments pushes environment changes on their own channel, same payload shape.
func emitEnvironments(e appcore.Emitter, changes ...ApiDataChange) {
	e.Emit(ChannelEnvironmentsChanged, ApiDataChanged{Changes: changes})
}

// EmitEnvironmentChanges pushes what an environment file load or write made stale, as one event.
func EmitEnvironmentChanges(e appcore.Emitter, ch environments.Changes) {
	var out []ApiDataChange
	if ch.List {
		out = append(out, environmentsChange())
	}
	if ch.Config {
		out = append(out, configChange())
	}
	ids := make([]string, 0, len(ch.Variables))
	for id := range ch.Variables {
		ids = append(ids, id)
	}
	sort.Strings(ids)
	for _, id := range ids {
		out = append(out, variablesChange(model.VariableScopeEnvironment, id))
	}
	if len(out) > 0 {
		emitEnvironments(e, out...)
	}
}

func treeChange() ApiDataChange { return ApiDataChange{Kind: ApiDataTree} }

func savedRequestChange(itemID string) ApiDataChange {
	return ApiDataChange{Kind: ApiDataSavedRequest, ItemID: itemID}
}

func variablesChange(scope model.VariableScope, ownerID string) ApiDataChange {
	return ApiDataChange{Kind: ApiDataVariables, Scope: scope, OwnerID: ownerID}
}

func environmentsChange() ApiDataChange { return ApiDataChange{Kind: ApiDataEnvironments} }

func configChange() ApiDataChange { return ApiDataChange{Kind: ApiDataConfig} }
