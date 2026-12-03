package repos

import (
	"database/sql"
	"encoding/json"
	"fmt"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/kiraschema"
	"github.com/kirathecat/kira-studio/internal/sqlb"
)

const (
	maxGrpcMessageBytes    = 64 * 1024
	maxGrpcStoredMessages  = 100
	grpcHistoryPerScopeCap = 30
)

// A var, not a const, only so SetGrpcHistoryByteBudgetForTest can shrink it for one test (mirrors
// response_history.go's own historyByteBudget/SetHistoryByteBudgetForTest split).
var grpcHistoryByteBudget = 32 * 1024 * 1024

type GrpcHistoryRepo struct {
	DB      *sql.DB
	Dialect sqlb.Dialect
}

type storedGrpcSnapshot struct {
	Target                  string                          `json:"target"`
	Method                  string                          `json:"method"`
	Streaming               string                          `json:"streaming"`
	Message                 string                          `json:"message"`
	RequestMessageTruncated bool                            `json:"requestMessageTruncated"`
	Metadata                []model.SavedGrpcMetaRow        `json:"metadata"`
	Messages                []model.GrpcCallSnapshotMessage `json:"messages"`
	MessagesElided          bool                            `json:"messagesElided"`
	Header                  []model.SavedGrpcMetaRow        `json:"header"`
	Trailer                 []model.SavedGrpcMetaRow        `json:"trailer"`
	// A single call carrying enough of them to push the marshaled snapshot past half the global byte
	// budget on its own would break the sweep's own safety invariant ("no single row can exceed the
	// budget") and empty the whole table, including the row just inserted.
	MetadataElided bool `json:"metadataElided,omitempty"`
}

// The caps live here, not in bridge/grpc.go — Record is the only writer, so they cannot be bypassed
// by a future caller.
func (r *GrpcHistoryRepo) Record(rec model.GrpcCallHistoryRecord) error {
	if err := rec.Validate(); err != nil {
		return err
	}

	var snap storedGrpcSnapshot
	_, err := grpcHistoryTable.Record(r.DB, r.Dialect,
		historyRecordInput{TabID: rec.TabID, ItemID: rec.ItemID, EnvironmentID: rec.EnvironmentID},
		grpcHistoryPerScopeCap, grpcHistoryByteBudget,
		func() ([]byte, error) {
			// The request message is capped at 256 KiB, response_history.go's maxHistoryBodyBytes (same
			// package: "the request body a user typed" is one policy).
			message := rec.Message
			requestMessageTruncated := false
			if len(message) > maxHistoryBodyBytes {
				message = capUTF8(message, maxHistoryBodyBytes)
				requestMessageTruncated = true
			}

			messages := make([]model.GrpcCallSnapshotMessage, 0, len(rec.Messages))
			for _, m := range rec.Messages {
				if len(messages) >= maxGrpcStoredMessages {
					break
				}
				if len(m.JSON) > maxGrpcMessageBytes {
					m.JSON = capUTF8(m.JSON, maxGrpcMessageBytes)
					m.Truncated = true
				}
				messages = append(messages, m)
			}
			messagesElided := rec.MessageCount > maxGrpcStoredMessages

			snap = storedGrpcSnapshot{
				Target: rec.Target, Method: rec.Method, Streaming: rec.Streaming,
				Message: message, RequestMessageTruncated: requestMessageTruncated, Metadata: rec.Metadata,
				Messages: messages, MessagesElided: messagesElided,
				Header: rec.Header, Trailer: rec.Trailer,
			}
			return json.Marshal(snap)
		},
		func() ([]byte, error) {
			// Cap the snapshot as a whole, not just field by field — Message and Messages are already
			// bounded (256 KiB / 100 × 64 KiB, well under half the budget), so a snapshot this large can
			// only mean Metadata/Header/Trailer (still uncapped) grew unreasonably.
			snap.Metadata = nil
			snap.Header = nil
			snap.Trailer = nil
			snap.MetadataElided = true
			return json.Marshal(snap)
		},
		func(tx *sql.Tx, id string, itemID *string, calledAt int64, environment string, storedBytes int, snapshotJSON []byte) error {
			c := kiraschema.APIGrpcHistory
			ib := r.Dialect.InsertInto(c.Table).Cols(
				c.ID, c.ItemID, c.TabID, c.CalledAt, c.Target, c.Method, c.Streaming, c.Environment,
				c.Code, c.CodeName, c.StatusMessage, c.ElapsedMs, c.MessageCount, c.MessageBytes, c.StoredBytes, c.SnapshotJSON,
			).Values(
				id, itemID, rec.TabID, calledAt, rec.Target, rec.Method, rec.Streaming, environment,
				rec.Code, rec.CodeName, rec.StatusMessage, rec.ElapsedMs, rec.MessageCount, rec.MessageBytes,
				storedBytes, string(snapshotJSON),
			)
			_, err := sqlb.Exec(tx, ib)
			return err
		},
	)
	return err
}

var grpcHistoryEntryColumns = func() []string {
	c := kiraschema.APIGrpcHistory
	return []string{
		c.ID, c.ItemID, c.TabID, c.CalledAt, c.Target, c.Method, c.Streaming, c.Environment,
		c.Code, c.CodeName, c.StatusMessage, c.ElapsedMs, c.MessageCount, c.MessageBytes, c.StoredBytes,
	}
}()

var grpcHistoryColumns = historyColumns{
	Table: kiraschema.APIGrpcHistory.Table, ID: kiraschema.APIGrpcHistory.ID,
	ItemID: kiraschema.APIGrpcHistory.ItemID, TabID: kiraschema.APIGrpcHistory.TabID,
	ScopeKey: kiraschema.APIGrpcHistory.ScopeKey, StoredBytes: kiraschema.APIGrpcHistory.StoredBytes,
	SnapshotJSON: kiraschema.APIGrpcHistory.SnapshotJSON, Time: kiraschema.APIGrpcHistory.CalledAt,
}

func scanGrpcHistoryEntry(row rowScanner) (model.GrpcCallHistoryEntry, error) {
	var (
		e      model.GrpcCallHistoryEntry
		itemID sql.NullString
	)
	if err := row.Scan(
		&e.ID, &itemID, &e.TabID, msISO(&e.CalledAt), &e.Target, &e.Method, &e.Streaming, &e.Environment,
		&e.Code, &e.CodeName, &e.StatusMessage, &e.ElapsedMs, &e.MessageCount, &e.MessageBytes, &e.StoredBytes,
	); err != nil {
		return model.GrpcCallHistoryEntry{}, err
	}
	if itemID.Valid {
		e.ItemID = &itemID.String
	}
	return e, nil
}

// grpcHistoryTable is the historyTable[T] instance List/Delete/Adopt/SweepOrphans below delegate
// to (T2-14) — api_grpc_history's own table name/scope/order column/summary columns/scan func.
var grpcHistoryTable = historyTable[model.GrpcCallHistoryEntry]{
	scope: "grpc_history", cols: grpcHistoryColumns,
	columns: grpcHistoryEntryColumns, scan: scanGrpcHistoryEntry,
}

// List is the summary projection (every column but snapshot_json), newest first — ≤
// grpcHistoryPerScopeCap by construction (Record's own trim).
func (r *GrpcHistoryRepo) List(scopeKey string) ([]model.GrpcCallHistoryEntry, error) {
	return grpcHistoryTable.List(r.DB, r.Dialect, scopeKey)
}

// Get decodes one row's snapshot_json and rebuilds Entry from the row's own summary columns —
// GetHistory (P107 I2-8) runs the shared query, this closure does the rest.
func (r *GrpcHistoryRepo) Get(id string) (model.GrpcCallSnapshot, error) {
	return GetHistory(r.DB, r.Dialect, grpcHistoryColumns, grpcHistoryEntryColumns, id, func(row rowScanner) (model.GrpcCallSnapshot, error) {
		var (
			e            model.GrpcCallHistoryEntry
			itemID       sql.NullString
			snapshotJSON string
		)
		if err := row.Scan(
			&e.ID, &itemID, &e.TabID, msISO(&e.CalledAt), &e.Target, &e.Method, &e.Streaming, &e.Environment,
			&e.Code, &e.CodeName, &e.StatusMessage, &e.ElapsedMs, &e.MessageCount, &e.MessageBytes, &e.StoredBytes,
			&snapshotJSON,
		); err != nil {
			return model.GrpcCallSnapshot{}, fmt.Errorf("repos/grpc_history: get: %w", err)
		}
		if itemID.Valid {
			e.ItemID = &itemID.String
		}

		var snap storedGrpcSnapshot
		if err := json.Unmarshal([]byte(snapshotJSON), &snap); err != nil {
			return model.GrpcCallSnapshot{}, fmt.Errorf("repos/grpc_history: decode snapshot %s: %w", id, err)
		}

		return model.GrpcCallSnapshot{
			Entry: e, Target: snap.Target, Method: snap.Method, Streaming: snap.Streaming,
			Message: snap.Message, RequestMessageTruncated: snap.RequestMessageTruncated,
			Metadata: snap.Metadata,
			Messages: snap.Messages, MessagesElided: snap.MessagesElided,
			MetadataElided: snap.MetadataElided,
			Header:         snap.Header, Trailer: snap.Trailer,
		}, nil
	})
}

// Delete removes one entry.
func (r *GrpcHistoryRepo) Delete(id string) error {
	return grpcHistoryTable.Delete(r.DB, r.Dialect, id)
}

// Clear removes every entry in one scope.
func (r *GrpcHistoryRepo) Clear(scopeKey string) error {
	c := kiraschema.APIGrpcHistory
	del := r.Dialect.DeleteFrom(c.Table)
	del.Where(del.Equal(c.ScopeKey, scopeKey))
	if _, err := sqlb.Exec(r.DB, del); err != nil {
		return fmt.Errorf("repos/grpc_history: clear: %w", err)
	}
	return nil
}

// Adopt moves a scratch tab's history onto a newly-saved request (mirrors
// response_history.go's own D14) — one UPDATE, scope follows via the generated column.
func (r *GrpcHistoryRepo) Adopt(tabID, itemID string) (int, error) {
	return grpcHistoryTable.Adopt(r.DB, r.Dialect, tabID, itemID)
}

// SweepOrphans deletes a scratch tab's history once its tab is gone — run once at launch beside
// response_history's own startup prune (mirrors D7).
func (r *GrpcHistoryRepo) SweepOrphans() error {
	return grpcHistoryTable.SweepOrphans(r.DB, r.Dialect)
}
