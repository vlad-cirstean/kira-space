package mongo

import (
	"context"
	"errors"
	"strings"

	"go.mongodb.org/mongo-driver/v2/bson"
	mongodriver "go.mongodb.org/mongo-driver/v2/mongo"
	"go.mongodb.org/mongo-driver/v2/mongo/options"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/page"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// Non-SQL console takes the engine's native form: db.<collection>.<method>(<args>). literal.go parses
// arguments; this file owns the grammar and per-method dispatch.

type parsedStatement struct {
	collection string
	method     string
	args       []any
	// limit bounds a cursor-returning statement's result; set by execute.
	limit page.ResultCap
}

var supportedConsoleMethods = func() map[string]bool {
	m := make(map[string]bool, len(model.MongoConsoleMethods))
	for _, name := range model.MongoConsoleMethods {
		m[name] = true
	}
	return m
}()

// writeConsoleMethods classifies MongoConsoleMethods for the read-only guard: insertOne..deleteMany write;
// find/findOne/countDocuments read. aggregate is decided per statement (isAggregateWrite): $out/$merge
// write.
var writeConsoleMethods = map[string]bool{
	"insertOne":  true,
	"insertMany": true,
	"updateOne":  true,
	"updateMany": true,
	"deleteOne":  true,
	"deleteMany": true,
}

// isAggregateWrite reports whether the pipeline has a $out or $merge stage. A pipeline that fails to parse
// is left to runStatement's asDocArray error.
func isAggregateWrite(stmt parsedStatement) bool {
	if len(stmt.args) == 0 || stmt.args[0] == nil {
		return false
	}
	pipeline, ok := stmt.args[0].(bson.A)
	if !ok {
		return false
	}
	for _, stage := range pipeline {
		d, ok := stage.(bson.D)
		if !ok {
			continue
		}
		for _, elem := range d {
			if elem.Key == "$out" || elem.Key == "$merge" {
				return true
			}
		}
	}
	return false
}

// isWriteStatement is the read-only guard's per-statement verdict, checked before dispatch; the contract
// disables writes, not console execution.
func isWriteStatement(stmt parsedStatement) bool {
	if stmt.method == "aggregate" {
		return isAggregateWrite(stmt)
	}
	return writeConsoleMethods[stmt.method]
}

// ClassifyStatement satisfies adapters.StatementClassifier over this package's own
// parseStatement/isWriteStatement — Mongo's grammar admits no schema statement (the model.
func (a *Adapter) ClassifyStatement(_ context.Context, statement string) (adapters.OpClass, error) {
	stmt, err := parseStatement(statement)
	if err != nil {
		return adapters.ClassUnknown, err
	}
	if isWriteStatement(stmt) {
		return adapters.ClassWrite, nil
	}
	return adapters.ClassRead, nil
}

// parseTarget reads `db.<coll>.<method>`, `db["<coll>"].<method>` and
// `db.getCollection("<coll>").<method>`; dotted segments before the method are one collection name.
func parseTarget(parser *LiteralParser) (collection, method string, err error) {
	if _, err = parser.ExpectIdent("db"); err != nil {
		return "", "", err
	}
	var parts []string
	if parser.PeekPunct("[") {
		name, err := parseCollectionString(parser, "[", "]")
		if err != nil {
			return "", "", err
		}
		parts = append(parts, name)
	} else {
		if err = parser.ExpectPunct("."); err != nil {
			return "", "", err
		}
		first, err := parser.ExpectIdent("")
		if err != nil {
			return "", "", err
		}
		if first == "getCollection" && parser.PeekPunct("(") {
			name, err := parseCollectionString(parser, "(", ")")
			if err != nil {
				return "", "", err
			}
			parts = append(parts, name)
		} else {
			parts = append(parts, first)
		}
	}
	for {
		if err = parser.ExpectPunct("."); err != nil {
			return "", "", err
		}
		ident, err := parser.ExpectIdent("")
		if err != nil {
			return "", "", err
		}
		if parser.PeekPunct("(") {
			return strings.Join(parts, "."), ident, nil
		}
		parts = append(parts, ident)
	}
}

func parseCollectionString(parser *LiteralParser, open, closer string) (string, error) {
	if err := parser.ExpectPunct(open); err != nil {
		return "", err
	}
	v, err := parser.ParseValue()
	if err != nil {
		return "", err
	}
	name, ok := v.(string)
	if !ok || name == "" {
		return "", adapters.T(adapters.CodeQuery, "backend.studio.adapter.mongoCollectionName.body", nil, nil)
	}
	if err := parser.ExpectPunct(closer); err != nil {
		return "", err
	}
	return name, nil
}

func parseStatement(text string) (parsedStatement, error) {
	parser, err := NewLiteralParser(strings.TrimSpace(text))
	if err != nil {
		return parsedStatement{}, err
	}
	collection, method, err := parseTarget(parser)
	if err != nil {
		return parsedStatement{}, err
	}
	if !supportedConsoleMethods[method] {
		return parsedStatement{}, adapters.New(adapters.CodeUnsupported,
			"unsupported console method: db."+collection+"."+method+"()", nil)
	}
	if err := parser.ExpectPunct("("); err != nil {
		return parsedStatement{}, err
	}
	var args []any
	if !parser.PeekPunct(")") {
		v, err := parser.ParseValue()
		if err != nil {
			return parsedStatement{}, err
		}
		// Resolve EJSON wrappers in every argument: a {$oid}/{$date}/{$numberLong} copied from the grid
		// would otherwise fail as an unknown operator or be stored as a literal wrapper object (MongoDB
		// 5.0+ accepts $-prefixed nested names).
		args = append(args, ResolveEJSONWrappers(v))
		for parser.PeekPunct(",") {
			_ = parser.ExpectPunct(",")
			v, err := parser.ParseValue()
			if err != nil {
				return parsedStatement{}, err
			}
			args = append(args, ResolveEJSONWrappers(v))
		}
	}
	if err := parser.ExpectPunct(")"); err != nil {
		return parsedStatement{}, err
	}
	if !parser.AtEnd() {
		return parsedStatement{}, adapters.T(adapters.CodeQuery, "backend.studio.adapter.trailingContentStatement.body", nil, nil)
	}
	return parsedStatement{collection: collection, method: method, args: args}, nil
}

func asDoc(value any, label string) (bson.D, error) {
	d, ok := value.(bson.D)
	if !ok {
		return nil, adapters.New(adapters.CodeQuery, label+" must be a document literal", nil)
	}
	return d, nil
}

func asDocArray(value any, label string) ([]bson.D, error) {
	a, ok := value.(bson.A)
	if !ok {
		return nil, adapters.New(adapters.CodeQuery, label+" must be an array", nil)
	}
	out := make([]bson.D, len(a))
	for i, v := range a {
		d, err := asDoc(v, label)
		if err != nil {
			return nil, err
		}
		out[i] = d
	}
	return out, nil
}

func pushDoc(builder *page.DocumentPageBuilder, doc bson.D) error {
	id := ""
	if idVal, ok := lookupField(doc, "_id"); ok {
		text, err := IDText(idVal)
		if err != nil {
			return mapError(err)
		}
		id = text
	}
	body, err := ejsonStringify(doc, true)
	if err != nil {
		return mapError(err)
	}
	builder.Push(id, body)
	return nil
}

func docsToPage(docs []bson.D) (page.DocumentPage, error) {
	builder := page.NewDocumentPageBuilder(false)
	for _, doc := range docs {
		if err := pushDoc(builder, doc); err != nil {
			return page.DocumentPage{}, err
		}
	}
	return builder.Finish(page.UnpagedPosition(len(docs))), nil
}

// statusPage renders acknowledgement results (insert/update/delete/count) as one status document per statement.
func statusPage(status bson.D) (page.DocumentPage, error) {
	builder := page.NewDocumentPageBuilder(true)
	body, err := ejsonStringify(status, true)
	if err != nil {
		return page.DocumentPage{}, mapError(err)
	}
	builder.Push("", body)
	return builder.Finish(page.UnpagedPosition(1)), nil
}

func argOrEmptyDoc(args []any, i int, label string) (bson.D, error) {
	if i >= len(args) || args[i] == nil {
		return bson.D{}, nil
	}
	return asDoc(args[i], label)
}

// statementRunner is one console method's own body — runStatement's dispatch table maps a method
// name straight to its runner, the map miss taking the place of the old switch's default arm.
type statementRunner func(ctx context.Context, collection *mongodriver.Collection, stmt parsedStatement, op *adapters.OpCtx, track TrackQuery) (page.DocumentPage, error)

var statementRunners = map[string]statementRunner{
	"find":           runFind,
	"findOne":        runFindOne,
	"insertOne":      runInsertOne,
	"insertMany":     runInsertMany,
	"updateOne":      runUpdateOne,
	"updateMany":     runUpdateMany,
	"deleteOne":      runDeleteOne,
	"deleteMany":     runDeleteMany,
	"countDocuments": runCountDocuments,
	"aggregate":      runAggregate,
}

// runCursorOp runs a cursor-returning call under RunWithAbortRace, streams documents up to limit; the
// deferred Close kills the server cursor.
func runCursorOp(ctx context.Context, track TrackQuery, limit page.ResultCap, open func(qctx context.Context) (*mongodriver.Cursor, error)) (page.DocumentPage, error) {
	return runTracked(ctx, track, func(qctx context.Context) (page.DocumentPage, error) {
		cursor, err := open(qctx)
		if err != nil {
			return page.DocumentPage{}, mapError(err)
		}
		defer cursor.Close(qctx)
		builder := page.NewDocumentPageBuilder(false)
		truncated := false
		for cursor.Next(qctx) {
			// Next just proved another document exists; stopping makes truncated mean "more existed".
			if limit.Reached(builder.RowCount(), builder.Bytes()) {
				truncated = true
				break
			}
			var doc bson.D
			if err := cursor.Decode(&doc); err != nil {
				return page.DocumentPage{}, mapError(err)
			}
			if err := pushDoc(builder, doc); err != nil {
				return page.DocumentPage{}, err
			}
		}
		if err := cursor.Err(); err != nil {
			return page.DocumentPage{}, mapError(err)
		}
		return builder.Finish(page.CappedPosition(builder.RowCount(), truncated)), nil
	})
}

func runFind(ctx context.Context, collection *mongodriver.Collection, stmt parsedStatement, op *adapters.OpCtx, track TrackQuery) (page.DocumentPage, error) {
	filter, err := argOrEmptyDoc(stmt.args, 0, "find() filter")
	if err != nil {
		return page.DocumentPage{}, err
	}
	findOpts := options.Find().SetComment(op.OpID)
	if len(stmt.args) > 1 && stmt.args[1] != nil {
		projection, err := asDoc(stmt.args[1], "find() projection")
		if err != nil {
			return page.DocumentPage{}, err
		}
		findOpts.SetProjection(projection)
	}
	return runCursorOp(ctx, track, stmt.limit, func(qctx context.Context) (*mongodriver.Cursor, error) {
		return collection.Find(qctx, filter, findOpts)
	})
}

func runFindOne(ctx context.Context, collection *mongodriver.Collection, stmt parsedStatement, op *adapters.OpCtx, track TrackQuery) (page.DocumentPage, error) {
	filter, err := argOrEmptyDoc(stmt.args, 0, "findOne() filter")
	if err != nil {
		return page.DocumentPage{}, err
	}
	doc, err := runTracked(ctx, track, func(qctx context.Context) (bson.D, error) {
		var out bson.D
		err := collection.FindOne(qctx, filter, options.FindOne().SetComment(op.OpID)).Decode(&out)
		if err != nil {
			if errors.Is(err, mongodriver.ErrNoDocuments) {
				return nil, nil
			}
			return nil, mapError(err)
		}
		return out, nil
	})
	if err != nil {
		return page.DocumentPage{}, err
	}
	if doc == nil {
		return docsToPage(nil)
	}
	return docsToPage([]bson.D{doc})
}

func runInsertOne(ctx context.Context, collection *mongodriver.Collection, stmt parsedStatement, op *adapters.OpCtx, track TrackQuery) (page.DocumentPage, error) {
	if len(stmt.args) == 0 {
		return page.DocumentPage{}, adapters.T(adapters.CodeQuery, "backend.studio.adapter.mongoInsertOneDocument.body", map[string]string{"method": "insertOne"}, nil)
	}
	doc, err := asDoc(stmt.args[0], "insertOne() document")
	if err != nil {
		return page.DocumentPage{}, err
	}
	result, err := runTracked(ctx, track, func(qctx context.Context) (*mongodriver.InsertOneResult, error) {
		r, err := collection.InsertOne(qctx, doc, options.InsertOne().SetComment(op.OpID))
		if err != nil {
			return nil, mapError(err)
		}
		return r, nil
	})
	if err != nil {
		return page.DocumentPage{}, err
	}
	return statusPage(bson.D{{Key: "acknowledged", Value: result.Acknowledged}, {Key: "insertedId", Value: result.InsertedID}})
}

func runInsertMany(ctx context.Context, collection *mongodriver.Collection, stmt parsedStatement, op *adapters.OpCtx, track TrackQuery) (page.DocumentPage, error) {
	if len(stmt.args) == 0 {
		return page.DocumentPage{}, adapters.T(adapters.CodeQuery, "backend.studio.adapter.mongoInsertManyDocuments.body", map[string]string{"method": "insertMany"}, nil)
	}
	docs, err := asDocArray(stmt.args[0], "insertMany() documents")
	if err != nil {
		return page.DocumentPage{}, err
	}
	anyDocs := make([]any, len(docs))
	for i, d := range docs {
		anyDocs[i] = d
	}
	result, err := runTracked(ctx, track, func(qctx context.Context) (*mongodriver.InsertManyResult, error) {
		r, err := collection.InsertMany(qctx, anyDocs, options.InsertMany().SetComment(op.OpID))
		if err != nil {
			return nil, mapError(err)
		}
		return r, nil
	})
	if err != nil {
		return page.DocumentPage{}, err
	}
	return statusPage(bson.D{{Key: "acknowledged", Value: result.Acknowledged}, {Key: "insertedCount", Value: len(result.InsertedIDs)}})
}

// runFilterUpdateOp is the shared updateOne/updateMany shape; status is the caller's closure (updateOne
// reports upsertedId).
func runFilterUpdateOp(ctx context.Context, stmt parsedStatement, methodName string, track TrackQuery,
	call func(ctx context.Context, filter, update bson.D) (*mongodriver.UpdateResult, error),
	status func(*mongodriver.UpdateResult) bson.D,
) (page.DocumentPage, error) {
	if len(stmt.args) < 2 {
		return page.DocumentPage{}, adapters.New(adapters.CodeQuery, methodName+"() update must be a document literal", nil)
	}
	filter, err := asDoc(stmt.args[0], methodName+"() filter")
	if err != nil {
		return page.DocumentPage{}, err
	}
	update, err := asDoc(stmt.args[1], methodName+"() update")
	if err != nil {
		return page.DocumentPage{}, err
	}
	result, err := runTracked(ctx, track, func(qctx context.Context) (*mongodriver.UpdateResult, error) {
		return call(qctx, filter, update)
	})
	if err != nil {
		return page.DocumentPage{}, err
	}
	return statusPage(status(result))
}

func runUpdateOne(ctx context.Context, collection *mongodriver.Collection, stmt parsedStatement, op *adapters.OpCtx, track TrackQuery) (page.DocumentPage, error) {
	return runFilterUpdateOp(ctx, stmt, "updateOne", track,
		func(qctx context.Context, filter, update bson.D) (*mongodriver.UpdateResult, error) {
			r, err := collection.UpdateOne(qctx, filter, update, options.UpdateOne().SetComment(op.OpID))
			if err != nil {
				return nil, mapError(err)
			}
			return r, nil
		},
		func(r *mongodriver.UpdateResult) bson.D {
			return bson.D{
				{Key: "matchedCount", Value: r.MatchedCount},
				{Key: "modifiedCount", Value: r.ModifiedCount},
				{Key: "upsertedId", Value: r.UpsertedID},
			}
		})
}

func runUpdateMany(ctx context.Context, collection *mongodriver.Collection, stmt parsedStatement, op *adapters.OpCtx, track TrackQuery) (page.DocumentPage, error) {
	return runFilterUpdateOp(ctx, stmt, "updateMany", track,
		func(qctx context.Context, filter, update bson.D) (*mongodriver.UpdateResult, error) {
			r, err := collection.UpdateMany(qctx, filter, update, options.UpdateMany().SetComment(op.OpID))
			if err != nil {
				return nil, mapError(err)
			}
			return r, nil
		},
		func(r *mongodriver.UpdateResult) bson.D {
			return bson.D{
				{Key: "matchedCount", Value: r.MatchedCount},
				{Key: "modifiedCount", Value: r.ModifiedCount},
			}
		})
}

// runFilterOnlyOp is the shared deleteOne/deleteMany/countDocuments shape: optional filter (default {}
// unless explicitFilter), one call, one-key status page.
func runFilterOnlyOp[R any](ctx context.Context, stmt parsedStatement, argLabel string, explicitFilter bool, track TrackQuery,
	call func(ctx context.Context, filter bson.D) (R, error), status func(R) bson.D,
) (page.DocumentPage, error) {
	var filter bson.D
	var err error
	if explicitFilter {
		// mongosh refuses a bare delete; a missing filter must never widen to every document.
		if len(stmt.args) == 0 {
			return page.DocumentPage{}, adapters.New(adapters.CodeQuery,
				argLabel+" is required; pass {} to match every document", nil)
		}
		filter, err = asDoc(stmt.args[0], argLabel)
	} else {
		filter, err = argOrEmptyDoc(stmt.args, 0, argLabel)
	}
	if err != nil {
		return page.DocumentPage{}, err
	}
	result, err := runTracked(ctx, track, func(qctx context.Context) (R, error) {
		return call(qctx, filter)
	})
	if err != nil {
		return page.DocumentPage{}, err
	}
	return statusPage(status(result))
}

func runDeleteOne(ctx context.Context, collection *mongodriver.Collection, stmt parsedStatement, op *adapters.OpCtx, track TrackQuery) (page.DocumentPage, error) {
	return runFilterOnlyOp(ctx, stmt, "deleteOne() filter", true, track,
		func(qctx context.Context, filter bson.D) (*mongodriver.DeleteResult, error) {
			r, err := collection.DeleteOne(qctx, filter, options.DeleteOne().SetComment(op.OpID))
			if err != nil {
				return nil, mapError(err)
			}
			return r, nil
		},
		func(r *mongodriver.DeleteResult) bson.D { return bson.D{{Key: "deletedCount", Value: r.DeletedCount}} })
}

func runDeleteMany(ctx context.Context, collection *mongodriver.Collection, stmt parsedStatement, op *adapters.OpCtx, track TrackQuery) (page.DocumentPage, error) {
	return runFilterOnlyOp(ctx, stmt, "deleteMany() filter", true, track,
		func(qctx context.Context, filter bson.D) (*mongodriver.DeleteResult, error) {
			r, err := collection.DeleteMany(qctx, filter, options.DeleteMany().SetComment(op.OpID))
			if err != nil {
				return nil, mapError(err)
			}
			return r, nil
		},
		func(r *mongodriver.DeleteResult) bson.D { return bson.D{{Key: "deletedCount", Value: r.DeletedCount}} })
}

func runCountDocuments(ctx context.Context, collection *mongodriver.Collection, stmt parsedStatement, op *adapters.OpCtx, track TrackQuery) (page.DocumentPage, error) {
	return runFilterOnlyOp(ctx, stmt, "countDocuments() filter", false, track,
		func(qctx context.Context, filter bson.D) (int64, error) {
			n, err := collection.CountDocuments(qctx, filter, options.Count().SetComment(op.OpID))
			if err != nil {
				return 0, mapError(err)
			}
			return n, nil
		},
		func(n int64) bson.D { return bson.D{{Key: "count", Value: n}} })
}

func runAggregate(ctx context.Context, collection *mongodriver.Collection, stmt parsedStatement, op *adapters.OpCtx, track TrackQuery) (page.DocumentPage, error) {
	var pipeline []bson.D
	if len(stmt.args) > 0 && stmt.args[0] != nil {
		p, err := asDocArray(stmt.args[0], "aggregate() pipeline")
		if err != nil {
			return page.DocumentPage{}, err
		}
		pipeline = p
	}
	return runCursorOp(ctx, track, stmt.limit, func(qctx context.Context) (*mongodriver.Cursor, error) {
		return collection.Aggregate(qctx, pipeline, options.Aggregate().SetComment(op.OpID))
	})
}

func runStatement(ctx context.Context, db *mongodriver.Database, stmt parsedStatement, op *adapters.OpCtx, track TrackQuery) (page.DocumentPage, error) {
	runner, ok := statementRunners[stmt.method]
	if !ok {
		return page.DocumentPage{}, adapters.New(adapters.CodeUnsupported,
			"unsupported console method: db."+stmt.collection+"."+stmt.method+"()", nil)
	}
	return runner(ctx, db.Collection(stmt.collection), stmt, op, track)
}

// execute: one op-log row per batch, CheckCancelled between statements, one page per statement. Parse and
// read-only-check every statement up front: parsing lazily let a late typo discard committed earlier
// writes, and a rerun double-applied them.
func execute(ctx context.Context, db *mongodriver.Database, readOnly bool, op *adapters.OpCtx, statements []string, track TrackQuery, limit page.ResultCap) ([]page.Page, error) {
	if len(statements) == 0 {
		return nil, adapters.T(adapters.CodeQuery, "backend.studio.adapter.noStatements.body", nil, nil)
	}
	op.SetCommand(adapters.JoinConsoleStatements(statements, "//"))

	parsed := make([]parsedStatement, len(statements))
	for i, text := range statements {
		stmt, err := parseStatement(text)
		if err != nil {
			return nil, err
		}
		if readOnly && isWriteStatement(stmt) {
			return nil, adapters.AssertWritable(true)
		}
		parsed[i] = stmt
	}

	pages := make([]page.Page, 0, len(parsed))
	for _, stmt := range parsed {
		if err := adapters.CheckCancelled(ctx); err != nil {
			return nil, err
		}
		stmt.limit = limit
		p, err := runStatement(ctx, db, stmt, op, track)
		if err != nil {
			return nil, err
		}
		pages = append(pages, p)
		limit = adapters.RemainingCap(limit, p.Size())
	}
	return pages, nil
}

// RedactStatement satisfies adapters.StatementRedactor: arguments are documents (data), so only
// the `db.<collection>.<method>(…)` shape is kept.
func (a *Adapter) RedactStatement(statement string) (string, bool) {
	parser, err := NewLiteralParser(strings.TrimSpace(statement))
	if err != nil {
		return "", false
	}
	collection, method, err := parseTarget(parser)
	if err != nil {
		return "", false
	}
	return "db." + collection + "." + method + "(…)", true
}
