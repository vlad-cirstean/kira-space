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

// idText is EJSON.stringify(doc._id, {relaxed:false}). MarshalExtJSON cannot encode a bare scalar, so wrap
// in a one-field document and strip the wrapper. literal.go must accept the output.
func IDText(id any) (string, error) {
	data, err := bson.MarshalExtJSON(bson.D{{Key: "v", Value: id}}, true, false)
	if err != nil {
		return "", err
	}
	s := strings.TrimPrefix(string(data), `{"v":`)
	return strings.TrimSuffix(s, "}"), nil
}

// canonical=true (id/body text, byte-exact round-trip through literal.go) vs relaxed (op.SetCommand filter
// text, human-readable plain numbers).
func ejsonStringify(v any, canonical bool) (string, error) {
	data, err := bson.MarshalExtJSON(v, canonical, false)
	if err != nil {
		return "", err
	}
	return string(data), nil
}

// readReq is the field subset of adapters.ReadRequest readPage needs, minus Path (already
// resolved by the caller into db/collection).
type readReq = adapters.ReadReq

// readSortPlan resolves sort/keyset eligibility. mongoDirection (sort) and scanDirection (find) differ only
// for a "before" scan, reversed to display order after fetching.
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
	idOnlySort := len(sortTerms) == 0 || (len(sortTerms) == 1 && sortTerms[0].Column == "_id")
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

// buildKeysetFilter adds the _id keyset boundary from the cursor token; the operator follows
// plan.scanDirection, not the request direction.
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

// buildFindOptions assembles find()'s own options — limit, projection, sort, skip — from req and
// the already-resolved sort plan.
func buildFindOptions(req readReq, plan readSortPlan, op *adapters.OpCtx) (*options.FindOptionsBuilder, error) {
	limit, err := adapters.SafeInt(req.PageSize+1, "page size") // D24's +1 probe, mirroring the SQL adapters
	if err != nil {
		return nil, err
	}
	findOpts := options.Find().SetLimit(int64(limit)).SetComment(op.OpID)
	// req.Projection maps to a find() inclusion projection. _id is never listed: inclusion returns it by
	// default and this adapter never sends _id: 0, so identity survives any picker state.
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

// buildKeysetTokens computes readPage's next/prev page tokens from the already-reversed
// displayDocs — only meaningful under the _id-keyset strategy (plan.idOnlySort), nil/nil otherwise.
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

// buildReadPage is readPage's reverse/probe/token tail: turns the fetched (pageSize+1-probed) docs
// into a page.DocumentPage, including the _id-keyset next/prev tokens when idOnlySort applies.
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
	// A document with no _id (reachable via a $project: {_id: 0} view) made doc.Lookup return an invalid
	// type IDText cannot stringify and failed the page. Treat as an empty id (as the console's docsToPage)
	// and force offset pagination: keyset needs a real _id boundary.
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
		// A keyset cursor with no known _id has no offset: restart at 0, the same safe degradation as an
		// unkeysettable sort.
		o := req.Cursor.Offset
		offsetPtr = &o
	}

	position := page.PagePosition{
		Offset: offsetPtr, PageSize: req.PageSize, HasMore: hasMore,
		NextToken: nextToken, PrevToken: prevToken, Strategy: strategy,
	}
	return builder.Finish(position), nil
}

// readPage ports read.ts's readPage. _id-keyset when the request is unsorted or sorted purely by
// _id; skip/limit fallback for any other sort.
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

	fingerprint := adapters.RequestFingerprint(struct {
		Path     string          `json:"path"`
		Filter   *string         `json:"filter"`
		Sort     *model.SortSpec `json:"sort"`
		PageSize int             `json:"pageSize"`
	}{collectionName, req.Filter, req.Sort, req.PageSize})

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

	// Keep docs as bson.Raw: the id/body text only re-marshals to EJSON, so decoding to bson.D built a
	// reflection tree for nothing. bson.MarshalExtJSON streams raw bytes straight into the EJSON writer.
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

// bsonSortTiers is MongoDB's cross-BSON-type sort order collapsed into tiers. Numeric aliases share a tier
// (compared by value). Type bracketing bites only across tiers (a string $gt never matches an ObjectId).
// minKey/maxKey bound the order.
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

// typeAliasesAfter/Before return every $type alias sorting strictly after/before tierAlias's tier, for
// keysetIDCondition's $or arm.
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

// bsonTypeAliasFor names the $type alias of a decoded page-token boundary value; false means an unrecognized type.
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
		// Any one numeric alias works: bsonSortTiers keeps all four in the same tier, and Mongo's
		// own $gt/$lt already compares numeric BSON subtypes by value with no widening needed.
		return "double", true
	default:
		return "", false
	}
}

// keysetIDCondition: a bare {_id:{$gt/$lt: boundary}} matches only _id values of the boundary's BSON type
// (query comparison type-brackets), so with mixed _id types (applyInsert mints ObjectIds) a page ending on
// one type strands the rest. An $or over every type on the correct side closes that and stays indexable.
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

// mergeKeysetIDCondition combines the keyset boundary with the caller's _id constraint. Folding into one
// document drops a scalar _id when setField overwrites it; $and handles either shape and avoids duplicate
// operators. The flatten fast path fires only for a bare (non-widened) idCond.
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

// countRows: estimatedDocumentCount() by default (Caps.ExactCount false); countDocuments() only with a
// non-empty filter, since an estimate ignores filters.
func countRows(ctx context.Context, db *mongodriver.Database, collectionName string, filter *string, op *adapters.OpCtx, track TrackQuery) (adapters.CountResult, error) {
	collection := db.Collection(collectionName)
	parsedFilter, err := ParseFilterObject(filter)
	if err != nil {
		return adapters.CountResult{}, err
	}
	wantsExact := filter != nil && strings.TrimSpace(*filter) != ""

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

	// EstimatedDocumentCount has no comment/killOp tag in the driver; one fast metadata command, so no
	// cancel gap in practice.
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
