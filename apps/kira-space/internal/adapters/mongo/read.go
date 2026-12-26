package mongo

import (
	"context"
	"strings"
	"time"

	"go.mongodb.org/mongo-driver/v2/bson"
	mongodriver "go.mongodb.org/mongo-driver/v2/mongo"
	"go.mongodb.org/mongo-driver/v2/mongo/options"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/page"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// IDText is EJSON.stringify(doc._id, {relaxed:false}); literal.go must accept the output.
func IDText(id any) (string, error) {
	data, err := bson.MarshalExtJSON(bson.D{{Key: "v", Value: id}}, true, false)
	if err != nil {
		return "", err
	}
	s := strings.TrimPrefix(string(data), `{"v":`)
	return strings.TrimSuffix(s, "}"), nil
}

// canonical=true is byte-exact for id/body text; relaxed is human-readable for op.SetCommand
// filters.
func ejsonStringify(v any, canonical bool) (string, error) {
	data, err := bson.MarshalExtJSON(v, canonical, false)
	if err != nil {
		return "", err
	}
	return string(data), nil
}

// readReq is adapters.ReadReq minus the path the caller already resolved.
type readReq = adapters.ReadReq

// readSortPlan resolves sort and keyset eligibility; mongoDirection and scanDirection differ only
// for "before".
type readSortPlan struct {
	sortTerms     []model.SortTerm
	idOnlySort    bool
	wantsKeyset   bool
	reverseRows   bool
	scanDirection int
}

func resolveReadSortPlan(req readReq) (readSortPlan, error) {
	if req.Sort != nil && req.Sort.Kind == "text" {
		return readSortPlan{}, adapters.Unsupported("mongodb", "a free-text sort expression")
	}
	var sortTerms []model.SortTerm
	if req.Sort != nil && req.Sort.Kind == "structured" {
		sortTerms = req.Sort.Terms
	}
	// NoImplicitOrder leaves an unsorted read unordered: no default _id sort and no keyset.
	idOnlySort := (len(sortTerms) == 0 && !req.NoImplicitOrder) ||
		(len(sortTerms) == 1 && sortTerms[0].Column == "_id")
	direction := "asc"
	if len(sortTerms) > 0 {
		direction = sortTerms[0].Direction
	}
	wantsKeyset := req.Cursor.Mode == "after" || req.Cursor.Mode == "before"
	if wantsKeyset && !idOnlySort {
		return readSortPlan{}, adapters.Contract("keyset pagination is unavailable for this sort; the client must use an offset cursor", nil)
	}
	reverseRows := req.Cursor.Mode == "before" && idOnlySort
	mongoDirection := 1
	if direction == "desc" {
		mongoDirection = -1
	}
	scanDirection := mongoDirection
	if reverseRows {
		scanDirection = -mongoDirection
	}
	return readSortPlan{sortTerms, idOnlySort, wantsKeyset, reverseRows, scanDirection}, nil
}

// buildKeysetFilter adds the _id boundary from the cursor token.
func buildKeysetFilter(req readReq, plan readSortPlan, baseFilter bson.D, fingerprint string) (bson.D, error) {
	if !(plan.idOnlySort && plan.wantsKeyset && req.Cursor.Mode != "offset") {
		return baseFilter, nil
	}
	keyValues, err := adapters.DecodePageToken(req.Cursor.Token, fingerprint)
	if err != nil {
		return nil, err
	}
	if len(keyValues) != 1 {
		return nil, adapters.Contract("malformed page token", nil)
	}
	boundaryID, err := ParseJSON5Literal(keyValues[0])
	if err != nil {
		return nil, adapters.Contract("malformed page token", nil)
	}
	boundaryID = ResolveEJSONWrappers(boundaryID)
	cmpOp := "$gt"
	if plan.scanDirection == -1 {
		cmpOp = "$lt"
	}
	return mergeKeysetIDCondition(baseFilter, cmpOp, boundaryID), nil
}

// buildFindOptions assembles find()'s limit, projection, sort and skip.
func buildFindOptions(req readReq, plan readSortPlan, op *adapters.OpCtx) (*options.FindOptionsBuilder, error) {
	limit, err := adapters.SafeInt(req.PageSize+1, "page size") // +1 row probes for a next page
	if err != nil {
		return nil, err
	}
	findOpts := options.Find().SetLimit(int64(limit)).SetComment(op.OpID)
	// _id is never in an inclusion projection nor excluded, so identity survives.
	if len(req.Projection) > 0 {
		proj := make(bson.D, len(req.Projection))
		for i, field := range req.Projection {
			proj[i] = bson.E{Key: field, Value: 1}
		}
		findOpts.SetProjection(proj)
	}
	if plan.idOnlySort {
		findOpts.SetSort(bson.D{{Key: "_id", Value: plan.scanDirection}})
	} else if len(plan.sortTerms) > 0 {
		sortDoc := make(bson.D, len(plan.sortTerms))
		for i, t := range plan.sortTerms {
			d := 1
			if t.Direction == "desc" {
				d = -1
			}
			sortDoc[i] = bson.E{Key: t.Column, Value: d}
		}
		findOpts.SetSort(sortDoc)
	}
	// The > 0 test keeps the ordinary first page issuing no skip at all.
	if req.Cursor.Mode == "offset" && req.Cursor.Offset > 0 {
		offset, err := adapters.SafeInt(req.Cursor.Offset, "offset")
		if err != nil {
			return nil, err
		}
		findOpts.SetSkip(int64(offset))
	}
	return findOpts, nil
}

// buildKeysetTokens computes next/prev tokens; nil/nil unless the _id keyset applies.
func buildKeysetTokens(req readReq, plan readSortPlan, displayDocs []bson.Raw, probedExtra bool, fingerprint string) (nextToken, prevToken *string, err error) {
	if !plan.idOnlySort || len(displayDocs) == 0 {
		return nil, nil, nil
	}
	rowCount := len(displayDocs)
	hasForward := probedExtra
	if req.Cursor.Mode == "before" {
		hasForward = true
	}
	var hasBackward bool
	switch req.Cursor.Mode {
	case "before":
		hasBackward = probedExtra
	case "after":
		hasBackward = true
	default:
		hasBackward = req.Cursor.Offset > 0
	}
	if hasForward {
		text, err := IDText(displayDocs[rowCount-1].Lookup("_id"))
		if err != nil {
			return nil, nil, mapError(err)
		}
		token := adapters.EncodePageToken([]string{text}, fingerprint)
		nextToken = &token
	}
	if hasBackward {
		text, err := IDText(displayDocs[0].Lookup("_id"))
		if err != nil {
			return nil, nil, mapError(err)
		}
		token := adapters.EncodePageToken([]string{text}, fingerprint)
		prevToken = &token
	}
	return nextToken, prevToken, nil
}

// buildReadPage reverses, probes and tokenizes fetched docs into a page.
func buildReadPage(req readReq, plan readSortPlan, docs []bson.Raw, fingerprint string) (page.DocumentPage, error) {
	probedExtra := len(docs) > req.PageSize
	keptDocs := docs
	if probedExtra {
		keptDocs = docs[:req.PageSize]
	}
	displayDocs := keptDocs
	if plan.reverseRows {
		displayDocs = make([]bson.Raw, len(keptDocs))
		for i, d := range keptDocs {
			displayDocs[len(keptDocs)-1-i] = d
		}
	}
	rowCount := len(displayDocs)

	builder := page.NewDocumentPageBuilder(false)
	// A document without _id (`$project: {_id: 0}`) forces offset pagination.
	anyMissingID := false
	for _, doc := range displayDocs {
		idStr := ""
		if idVal, err := doc.LookupErr("_id"); err == nil {
			idStr, err = IDText(idVal)
			if err != nil {
				return page.DocumentPage{}, mapError(err)
			}
		} else {
			anyMissingID = true
		}
		bodyStr, err := ejsonStringify(doc, true)
		if err != nil {
			return page.DocumentPage{}, mapError(err)
		}
		builder.Push(idStr, bodyStr)
	}

	strategy := "offset"
	if plan.idOnlySort && !anyMissingID {
		strategy = "keyset"
	}
	hasMore := false
	if rowCount > 0 {
		if req.Cursor.Mode == "before" {
			hasMore = true
		} else {
			hasMore = probedExtra
		}
	}

	var nextToken, prevToken *string
	var err error
	if !anyMissingID {
		nextToken, prevToken, err = buildKeysetTokens(req, plan, displayDocs, probedExtra, fingerprint)
		if err != nil {
			return page.DocumentPage{}, err
		}
	}

	var offsetPtr *int
	if req.Cursor.Mode == "offset" || anyMissingID {
		// A keyset cursor without a known _id restarts at offset 0.
		o := req.Cursor.Offset
		offsetPtr = &o
	}

	position := page.PagePosition{
		Offset: offsetPtr, PageSize: req.PageSize, HasMore: hasMore,
		NextToken: nextToken, PrevToken: prevToken, Strategy: strategy,
	}
	return builder.Finish(position), nil
}

// readPage uses the _id keyset for unsorted or _id-sorted requests, else skip/limit.
func readPage(ctx context.Context, db *mongodriver.Database, collectionName string, req readReq, op *adapters.OpCtx, track TrackQuery) (page.DocumentPage, error) {
	plan, err := resolveReadSortPlan(req)
	if err != nil {
		return page.DocumentPage{}, err
	}
	collection := db.Collection(collectionName)
	baseFilter, err := ParseFilterObject(req.Filter)
	if err != nil {
		return page.DocumentPage{}, err
	}

	baseFilter, err = withConditions(baseFilter, req.Conditions)
	if err != nil {
		return page.DocumentPage{}, err
	}

	fingerprint := adapters.RequestFingerprint(struct {
		Path       string            `json:"path"`
		Filter     *string           `json:"filter"`
		Sort       *model.SortSpec   `json:"sort"`
		PageSize   int               `json:"pageSize"`
		Conditions []model.Condition `json:"conditions,omitempty"`
	}{collectionName, req.Filter, req.Sort, req.PageSize, req.Conditions})

	filter, err := buildKeysetFilter(req, plan, baseFilter, fingerprint)
	if err != nil {
		return page.DocumentPage{}, err
	}

	findOpts, err := buildFindOptions(req, plan, op)
	if err != nil {
		return page.DocumentPage{}, err
	}

	filterText, err := ejsonStringify(filter, false)
	if err != nil {
		return page.DocumentPage{}, mapError(err)
	}
	op.SetCommand("db." + collectionName + ".find(" + filterText + ")")

	// Keep bson.Raw: text only re-marshals to EJSON, no need to decode.
	docs, err := runTracked(ctx, track, func(queryCtx context.Context) ([]bson.Raw, error) {
		cursor, err := collection.Find(queryCtx, filter, findOpts)
		if err != nil {
			return nil, mapError(err)
		}
		defer cursor.Close(queryCtx)
		var out []bson.Raw
		if err := cursor.All(queryCtx, &out); err != nil {
			return nil, mapError(err)
		}
		return out, nil
	})
	if err != nil {
		return page.DocumentPage{}, err
	}

	return buildReadPage(req, plan, docs, fingerprint)
}

// lookupField returns d's value for key, and whether the key was present.
func lookupField(d bson.D, key string) (any, bool) {
	for _, e := range d {
		if e.Key == key {
			return e.Value, true
		}
	}
	return nil, false
}

// bsonSortTiers groups MongoDB's cross-type sort order into tiers; numeric aliases share one.
var bsonSortTiers = [][]string{
	{"minKey"},
	{"null"},
	{"double", "int", "long", "decimal"},
	{"string"},
	{"object"},
	{"array"},
	{"binData"},
	{"objectId"},
	{"bool"},
	{"date"},
	{"timestamp"},
	{"regex"},
	{"maxKey"},
}

func bsonTierIndex(alias string) int {
	for i, tier := range bsonSortTiers {
		for _, a := range tier {
			if a == alias {
				return i
			}
		}
	}
	return -1
}

// typeAliasesAfter/Before return $type aliases sorting after/before tierAlias's tier.
func typeAliasesAfter(tierAlias string) []string {
	idx := bsonTierIndex(tierAlias)
	if idx < 0 {
		return nil
	}
	var out []string
	for _, tier := range bsonSortTiers[idx+1:] {
		out = append(out, tier...)
	}
	return out
}

func typeAliasesBefore(tierAlias string) []string {
	idx := bsonTierIndex(tierAlias)
	if idx <= 0 {
		return nil
	}
	var out []string
	for _, tier := range bsonSortTiers[:idx] {
		out = append(out, tier...)
	}
	return out
}

// bsonTypeAliasFor names the $type alias of a page-token boundary value; false if unrecognized.
func bsonTypeAliasFor(v any) (string, bool) {
	switch v.(type) {
	case nil:
		return "null", true
	case string:
		return "string", true
	case bson.ObjectID:
		return "objectId", true
	case bool:
		return "bool", true
	case time.Time, bson.DateTime:
		return "date", true
	case bson.Timestamp:
		return "timestamp", true
	case bson.Binary:
		return "binData", true
	case bson.Regex:
		return "regex", true
	case bson.D:
		return "object", true
	case bson.A:
		return "array", true
	case int32, int64, float64, bson.Decimal128:
		// Any numeric alias works: one tier, and $gt/$lt compare numeric subtypes by value.
		return "double", true
	default:
		return "", false
	}
}

// keysetIDCondition: bare $gt/$lt match only the boundary's BSON type, hence $or.
func keysetIDCondition(cmpOp string, boundaryID any) bson.D {
	direct := bson.D{{Key: "_id", Value: bson.D{{Key: cmpOp, Value: boundaryID}}}}
	alias, ok := bsonTypeAliasFor(boundaryID)
	if !ok {
		return direct
	}
	var widerAliases []string
	if cmpOp == "$gt" {
		widerAliases = typeAliasesAfter(alias)
	} else {
		widerAliases = typeAliasesBefore(alias)
	}
	if len(widerAliases) == 0 {
		return direct
	}
	return bson.D{{Key: "$or", Value: bson.A{
		direct,
		bson.D{{Key: "_id", Value: bson.D{{Key: "$type", Value: widerAliases}}}},
	}}}
}

// mergeKeysetIDCondition uses $and so setField cannot drop a scalar _id.
func mergeKeysetIDCondition(baseFilter bson.D, cmpOp string, boundaryID any) bson.D {
	idCond := keysetIDCondition(cmpOp, boundaryID)
	if len(idCond) == 1 && idCond[0].Key == "_id" {
		if _, hasExistingID := lookupField(baseFilter, "_id"); !hasExistingID {
			return setField(baseFilter, "_id", idCond[0].Value)
		}
	}
	return bson.D{{Key: "$and", Value: bson.A{baseFilter, idCond}}}
}

// setField returns a copy of d with key set to value, appended if absent.
func setField(d bson.D, key string, value any) bson.D {
	out := make(bson.D, 0, len(d)+1)
	replaced := false
	for _, e := range d {
		if e.Key == key {
			out = append(out, bson.E{Key: key, Value: value})
			replaced = true
			continue
		}
		out = append(out, e)
	}
	if !replaced {
		out = append(out, bson.E{Key: key, Value: value})
	}
	return out
}

// countRows estimates unless a filter exists, since estimates ignore filters.
func countRows(ctx context.Context, db *mongodriver.Database, collectionName string, filter *string, conds []model.Condition, op *adapters.OpCtx, track TrackQuery) (adapters.CountResult, error) {
	collection := db.Collection(collectionName)
	parsedFilter, err := ParseFilterObject(filter)
	if err != nil {
		return adapters.CountResult{}, err
	}
	parsedFilter, err = withConditions(parsedFilter, conds)
	if err != nil {
		return adapters.CountResult{}, err
	}
	wantsExact := len(conds) > 0 || (filter != nil && strings.TrimSpace(*filter) != "")

	if wantsExact {
		value, err := runTracked(ctx, track, func(queryCtx context.Context) (int64, error) {
			n, err := collection.CountDocuments(queryCtx, parsedFilter, options.Count().SetComment(op.OpID))
			if err != nil {
				return 0, mapError(err)
			}
			return n, nil
		})
		if err != nil {
			return adapters.CountResult{}, err
		}
		return adapters.CountResult{Value: value, Exact: true}, nil
	}

	// EstimatedDocumentCount takes no comment/killOp tag; it is one fast metadata command.
	value, err := runTracked(ctx, track, func(queryCtx context.Context) (int64, error) {
		n, err := collection.EstimatedDocumentCount(queryCtx)
		if err != nil {
			return 0, mapError(err)
		}
		return n, nil
	})
	if err != nil {
		return adapters.CountResult{}, err
	}
	return adapters.CountResult{Value: value, Exact: false}, nil
}
