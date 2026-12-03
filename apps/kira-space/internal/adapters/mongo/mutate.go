package mongo

import (
	"bytes"
	"context"
	"strconv"

	"go.mongodb.org/mongo-driver/v2/bson"
	mongodriver "go.mongodb.org/mongo-driver/v2/mongo"
	"go.mongodb.org/mongo-driver/v2/mongo/options"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// documentSentinel is the key for a whole-document replace within the shared MutationRowOp schema; '$' never starts a real field.
const documentSentinel = "$document"

// parseIdKey parses the row key's _id text into a BSON value.
func parseIdKey(key model.RowValues) (any, error) {
	if len(key) != 1 || key[0].Name != "_id" {
		return nil, adapters.Contract("a document mutation key must be exactly { _id }", nil)
	}
	raw := key[0].Value
	if raw == nil {
		return nil, nil
	}
	// An _id is a value, not a document: ParseDocumentLiteral's parse and wrapper resolution without its object-only shape.
	value, err := ParseJSON5Literal(*raw)
	if err != nil {
		return nil, adapters.Contract("malformed _id in mutation key", nil)
	}
	return ResolveEJSONWrappers(value), nil
}

func renderOpText(op model.MutationRowOp, collectionName string) (string, error) {
	switch op.Kind {
	case "update":
		doc, ok := op.Changes.Get(documentSentinel)
		if !ok || doc == nil {
			return "", adapters.Contract("document mutation requires a $document replacement", nil)
		}
		return "db." + collectionName + ".replaceOne({_id: ...}, " + *doc + ")", nil
	case "delete":
		return "db." + collectionName + ".deleteOne({_id: ...})", nil
	default: // insert
		doc, ok := op.Values.Get(documentSentinel)
		if !ok || doc == nil {
			return "", adapters.Contract("document mutation requires a $document body", nil)
		}
		return "db." + collectionName + ".insertOne(" + *doc + ")", nil
	}
}

// preview is synchronous: no network, no catalog lookup.
func preview(plan model.MutationPlan) ([]string, error) {
	_, objectSegment, err := requireTwoSegmentObjectPath(plan.Path, "mutate")
	if err != nil {
		return nil, err
	}
	collection := objectSegment.Name
	out := make([]string, len(plan.Ops))
	for i, op := range plan.Ops {
		text, err := renderOpText(op, collection)
		if err != nil {
			return nil, err
		}
		out[i] = text
	}
	return out, nil
}

// applyUpdate is a whole-document replaceOne keyed by _id, driven by the $document sentinel.
func applyUpdate(ctx context.Context, collection *mongodriver.Collection, op *adapters.OpCtx, rowOp model.MutationRowOp, track TrackQuery) (int, error) {
	id, err := parseIdKey(rowOp.Key)
	if err != nil {
		return 0, err
	}
	bodyText, ok := rowOp.Changes.Get(documentSentinel)
	if !ok || bodyText == nil {
		return 0, adapters.Contract("document mutation requires a $document replacement", nil)
	}
	parsed, err := ParseDocumentLiteral(*bodyText)
	if err != nil {
		return 0, err
	}
	// The key addresses the document, so an edited _id would be silently discarded.
	for _, e := range parsed {
		if e.Key == "_id" && !bsonValueEqual(e.Value, id) {
			return 0, adapters.T(adapters.CodeContract, "backend.studio.adapter.idEdit.body", nil, nil)
		}
	}
	replacement := setField(parsed, "_id", id)
	filter := bson.D{{Key: "_id", Value: id}}
	guarded := false
	// The loaded body rides along so a document changed since then is refused, not overwritten; matching the whole body keeps it atomic.
	if loaded, ok := rowOp.Expect.Get(documentSentinel); ok && loaded != nil {
		original, err := ParseDocumentLiteral(*loaded)
		if err != nil {
			return 0, err
		}
		filter = setField(original, "_id", id)
		guarded = true
	}
	matchedCount, err := runTracked(ctx, track, func(qctx context.Context) (int64, error) {
		result, err := collection.ReplaceOne(qctx, filter, replacement, options.Replace().SetComment(op.OpID))
		if err != nil {
			return 0, mapError(err)
		}
		return result.MatchedCount, nil
	})
	if err != nil {
		return 0, err
	}
	if matchedCount != 1 {
		if guarded {
			exists, err := runTracked(ctx, track, func(qctx context.Context) (int64, error) {
				return collection.CountDocuments(qctx, bson.D{{Key: "_id", Value: id}})
			})
			if err != nil {
				return 0, err
			}
			if exists > 0 {
				return 0, adapters.RowChanged("_id = " + keyText(rowOp.Key))
			}
		}
		return 0, adapters.New(adapters.CodeQuery,
			"expected update to affect exactly one document, matched "+strconv.FormatInt(matchedCount, 10), nil)
	}
	return int(matchedCount), nil
}

// bsonValueEqual compares two decoded values by their BSON encoding.
func bsonValueEqual(a, b any) bool {
	ab, errA := bson.Marshal(bson.D{{Key: "v", Value: a}})
	bb, errB := bson.Marshal(bson.D{{Key: "v", Value: b}})
	return errA == nil && errB == nil && bytes.Equal(ab, bb)
}

func keyText(key model.RowValues) string {
	if len(key) == 1 && key[0].Value != nil {
		return *key[0].Value
	}
	return "null"
}

// applyDelete deletes the document keyed by _id.
func applyDelete(ctx context.Context, collection *mongodriver.Collection, op *adapters.OpCtx, rowOp model.MutationRowOp, track TrackQuery) (int, error) {
	id, err := parseIdKey(rowOp.Key)
	if err != nil {
		return 0, err
	}
	deletedCount, err := runTracked(ctx, track, func(qctx context.Context) (int64, error) {
		result, err := collection.DeleteOne(qctx, bson.D{{Key: "_id", Value: id}}, options.DeleteOne().SetComment(op.OpID))
		if err != nil {
			return 0, mapError(err)
		}
		return result.DeletedCount, nil
	})
	if err != nil {
		return 0, err
	}
	if deletedCount != 1 {
		return 0, adapters.New(adapters.CodeQuery,
			"expected delete to affect exactly one document, deleted "+strconv.FormatInt(deletedCount, 10), nil)
	}
	return int(deletedCount), nil
}

// applyInsert is the default arm: the $document sentinel holds the new document's EJSON body; InsertOne assigns an ObjectID when _id is omitted.
func applyInsert(ctx context.Context, collection *mongodriver.Collection, op *adapters.OpCtx, rowOp model.MutationRowOp, track TrackQuery) (int, error) {
	bodyText, ok := rowOp.Values.Get(documentSentinel)
	if !ok || bodyText == nil {
		return 0, adapters.Contract("document mutation requires a $document body", nil)
	}
	parsed, err := ParseDocumentLiteral(*bodyText)
	if err != nil {
		return 0, err
	}
	acknowledged, err := runTracked(ctx, track, func(qctx context.Context) (bool, error) {
		result, err := collection.InsertOne(qctx, parsed, options.InsertOne().SetComment(op.OpID))
		if err != nil {
			return false, mapError(err)
		}
		return result.Acknowledged, nil
	})
	if err != nil {
		return 0, err
	}
	if !acknowledged {
		return 0, adapters.T(adapters.CodeQuery, "backend.studio.adapter.insertNotAcknowledged.body", nil, nil)
	}
	return 1, nil
}

// mutateDB applies the plan's row ops inside one read-only-checked pass.
func mutateDB(ctx context.Context, db *mongodriver.Database, op *adapters.OpCtx, readOnly bool, plan model.MutationPlan, track TrackQuery) (model.MutationResult, error) {
	// Read-only is enforced here, not only greyed out in the UI.
	if err := adapters.AssertWritable(readOnly); err != nil {
		return model.MutationResult{}, err
	}

	_, objectSegment, err := requireTwoSegmentObjectPath(plan.Path, "mutate")
	if err != nil {
		return model.MutationResult{}, err
	}
	collectionName := objectSegment.Name
	collection := db.Collection(collectionName)

	statements, err := preview(plan)
	if err != nil {
		return model.MutationResult{}, err
	}

	return adapters.RunKindDispatched(ctx, op, plan, readOnly, statements, adapters.DispatchUpdateDeleteInsert(
		func(ctx context.Context, rowOp model.MutationRowOp) (int, error) {
			return applyUpdate(ctx, collection, op, rowOp, track)
		},
		func(ctx context.Context, rowOp model.MutationRowOp) (int, error) {
			return applyDelete(ctx, collection, op, rowOp, track)
		},
		func(ctx context.Context, rowOp model.MutationRowOp) (int, error) {
			return applyInsert(ctx, collection, op, rowOp, track)
		},
	))
}
