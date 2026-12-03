package redis

import (
	"context"

	goredis "github.com/redis/go-redis/v9"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// Sentinels ride MutationRowOp (as mongo's $document); keySentinel names the key, as plan.path
// stops at a database.
const keySentinel = "_key"

// resolveDatabaseSegment checks only the leading database segment; a key path may follow at any
// depth.
func resolveDatabaseSegment(path model.NodePath) (string, error) {
	segs, err := adapters.RequirePathPrefix(path, "mutate", adapters.Seg("database"))
	if err != nil {
		return "", err
	}
	return segs[0].Name, nil
}

func keyNameFrom(values model.RowValues, label string) (string, error) {
	raw, ok := values.Get(keySentinel)
	if !ok || raw == nil || *raw == "" {
		return "", adapters.New(adapters.CodeQuery, "a redis "+label+" mutation requires a non-empty "+keySentinel, nil)
	}
	return *raw, nil
}

func renderOpText(op model.MutationRowOp) (string, error) {
	switch op.Kind {
	case "update":
		key, err := keyNameFrom(op.Key, "update")
		if err != nil {
			return "", err
		}
		value, err := adapters.ValueFrom(op.Changes, "update")
		if err != nil {
			return "", err
		}
		// KEEPTTL: a plain SET would clear an existing expiry on every edit.
		return "SET " + key + " " + value + " XX KEEPTTL", nil
	case "delete":
		key, err := keyNameFrom(op.Key, "delete")
		if err != nil {
			return "", err
		}
		return "DEL " + key, nil
	default: // insert
		key, err := keyNameFrom(op.Values, "insert")
		if err != nil {
			return "", err
		}
		value, err := adapters.ValueFrom(op.Values, "insert")
		if err != nil {
			return "", err
		}
		return "SET " + key + " " + value + " NX", nil
	}
}

// preview is synchronous: no network, no TYPE lookup.
func preview(plan model.MutationPlan) ([]string, error) {
	if _, err := resolveDatabaseSegment(plan.Path); err != nil {
		return nil, err
	}
	out := make([]string, len(plan.Ops))
	for i, op := range plan.Ops {
		text, err := renderOpText(op)
		if err != nil {
			return nil, err
		}
		out[i] = text
	}
	return out, nil
}

// assertEditableType: edit covers string-type keys only; other types need per-element semantics.
func assertEditableType(ctx context.Context, conn *goredis.Client, key string) error {
	rawType, err := conn.Type(ctx, key).Result()
	if err != nil {
		return mapError(err)
	}
	if rawType != "none" && rawType != "string" {
		return adapters.New(adapters.CodeUnsupported, "only string-type keys are editable in this version, "+key+" is "+rawType, nil)
	}
	return nil
}

// applyUpdate is mutateDB's "update" arm.
func applyUpdate(ctx context.Context, conn *goredis.Client, rowOp model.MutationRowOp) (int, error) {
	key, err := keyNameFrom(rowOp.Key, "update")
	if err != nil {
		return 0, err
	}
	value, err := adapters.ValueFrom(rowOp.Changes, "update")
	if err != nil {
		return 0, err
	}
	if err := assertEditableType(ctx, conn, key); err != nil {
		return 0, err
	}
	// KeepTTL keeps the expiry; XX stops a save recreating a key expired or deleted since the read.
	updated, err := conn.SetXX(ctx, key, value, goredis.KeepTTL).Result()
	if err != nil {
		return 0, mapError(err)
	}
	if !updated {
		return 0, adapters.New(adapters.CodeNotFound, "key no longer exists: "+key, nil)
	}
	return 1, nil
}

// applyDelete is the "delete" arm; DEL is type-agnostic across the six redis types.
func applyDelete(ctx context.Context, conn *goredis.Client, rowOp model.MutationRowOp) (int, error) {
	key, err := keyNameFrom(rowOp.Key, "delete")
	if err != nil {
		return 0, err
	}
	deleted, err := conn.Del(ctx, key).Result()
	if err != nil {
		return 0, mapError(err)
	}
	return int(deleted), nil
}

// applyInsert is the insert arm: NX, so a new key never overwrites; update (plain SET) does.
func applyInsert(ctx context.Context, conn *goredis.Client, rowOp model.MutationRowOp) (int, error) {
	key, err := keyNameFrom(rowOp.Values, "insert")
	if err != nil {
		return 0, err
	}
	value, err := adapters.ValueFrom(rowOp.Values, "insert")
	if err != nil {
		return 0, err
	}
	created, err := conn.SetNX(ctx, key, value, 0).Result()
	if err != nil {
		return 0, mapError(err)
	}
	if !created {
		return 0, adapters.New(adapters.CodeQuery, "key already exists: "+key, nil)
	}
	return 1, nil
}

// mutateDB applies the plan's row ops.
func mutateDB(ctx context.Context, conn *goredis.Client, op *adapters.OpCtx, readOnly bool, plan model.MutationPlan) (model.MutationResult, error) {
	// standard: enforced here, not only greyed out in the UI.
	if err := adapters.AssertWritable(readOnly); err != nil {
		return model.MutationResult{}, err
	}
	if _, err := resolveDatabaseSegment(plan.Path); err != nil {
		return model.MutationResult{}, err
	}

	statements, err := preview(plan)
	if err != nil {
		return model.MutationResult{}, err
	}

	return adapters.RunKindDispatched(ctx, op, plan, readOnly, statements, adapters.DispatchUpdateDeleteInsert(
		func(ctx context.Context, rowOp model.MutationRowOp) (int, error) {
			return applyUpdate(ctx, conn, rowOp)
		},
		func(ctx context.Context, rowOp model.MutationRowOp) (int, error) {
			return applyDelete(ctx, conn, rowOp)
		},
		func(ctx context.Context, rowOp model.MutationRowOp) (int, error) {
			return applyInsert(ctx, conn, rowOp)
		},
	))
}
