package repos

import (
	"database/sql"
	"fmt"
	"log/slog"

	"github.com/kirathecat/kira-studio/internal/kiraschema"
	"github.com/kirathecat/kira-studio/internal/kiratime"
	"github.com/kirathecat/kira-studio/internal/palette"
	"github.com/kirathecat/kira-studio/internal/sqlb"
	"github.com/kirathecat/kira-studio/internal/sqlitex"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// envSecretOwner repeats environments.SecretOwner, since environments imports this package.
const envSecretOwner = "environments"

// EnvironmentsRepo reads the environments the config files project and writes the active flag;
// environments.Store writes the rest.
type EnvironmentsRepo struct {
	db      *sql.DB
	cipher  Cipher
	Dialect sqlb.Dialect
}

// NewEnvironments takes the cipher that opens a history entry's sealed value.
func NewEnvironments(db *sql.DB, cipher Cipher) *EnvironmentsRepo {
	return &EnvironmentsRepo{db: db, cipher: cipher}
}

func coerceEnvironmentColor(id, color string) string {
	if palette.Valid(color) {
		return color
	}
	slog.Warn("repos/environments: environment has unrecognised colour, coercing to none", "scope", "storage/environments", "id", id, "color", color)
	return "none"
}

// ListEnvironments returns every environment in sort order.
func (r *EnvironmentsRepo) ListEnvironments() ([]model.Environment, error) {
	c := kiraschema.Environments
	sb := r.Dialect.Select(c.ID, c.Name, c.SortOrder, c.IsActive, c.Description, c.Color,
		"COALESCE("+c.Stem+" || '.environment.yaml', '')").From(c.Table).OrderBy(c.SortOrder, c.Name)
	rows, err := sqlb.Query(r.db, sb)
	if err != nil {
		return nil, fmt.Errorf("repos/environments: list: %w", err)
	}
	defer rows.Close()

	out := []model.Environment{}
	for rows.Next() {
		var (
			e        model.Environment
			isActive int
		)
		if err := rows.Scan(&e.ID, &e.Name, &e.SortOrder, &isActive, &e.Description, &e.Color, &e.File); err != nil {
			return nil, fmt.Errorf("repos/environments: scan: %w", err)
		}
		e.IsActive = isActive != 0
		e.Color = coerceEnvironmentColor(e.ID, e.Color)
		out = append(out, e)
	}
	if err := rows.Err(); err != nil {
		return nil, fmt.Errorf("repos/environments: rows: %w", err)
	}
	return out, nil
}

// SetActive keeps at most one active row in one transaction; id "" selects "No environment".
func (r *EnvironmentsRepo) SetActive(id string) error {
	tx, err := r.db.Begin()
	if err != nil {
		return fmt.Errorf("repos/environments: begin: %w", err)
	}
	defer func() { _ = tx.Rollback() }()

	c := kiraschema.Environments
	clear := r.Dialect.Update(c.Table)
	clear.Set(clear.Assign(c.IsActive, false))
	if _, err := sqlb.Exec(tx, clear); err != nil {
		return fmt.Errorf("repos/environments: clear active: %w", err)
	}
	if id != "" {
		set := r.Dialect.Update(c.Table)
		set.Set(set.Assign(c.IsActive, true), set.Assign(c.UpdatedAt, kiratime.NowMs())).Where(set.Equal(c.ID, id))
		res, err := sqlb.Exec(tx, set)
		if err != nil {
			return fmt.Errorf("repos/environments: set active %s: %w", id, err)
		}
		if err := sqlitex.RequireOneRow(res, "environment "+id); err != nil {
			return err
		}
	}
	if err := tx.Commit(); err != nil {
		return fmt.Errorf("repos/environments: commit: %w", err)
	}
	return nil
}

func (r *EnvironmentsRepo) table() varTable {
	c, h := kiraschema.EnvironmentVariables, kiraschema.EnvironmentVariableHistory
	return varTable{
		scope: model.VariableScopeEnvironment, table: c.Table, owner: c.EnvironmentID, id: c.ID, name: c.Name, sortOrder: c.SortOrder,
		isSecret: c.IsSecret, value: c.Value, desc: c.Description, secretRef: c.SecretRef, secretOwner: envSecretOwner,
		histTable: h.Table, histID: h.ID, histVariable: h.VariableID, histValue: h.Value, histSecret: h.IsSecret, histAt: h.RecordedAt,
		histSealed: h.SecretValue,
	}
}

// Variables returns one environment's variables, ordered dense by sort_order.
func (r *EnvironmentsRepo) Variables(environmentID string) ([]model.Variable, error) {
	return r.table().list(r.db, r.Dialect, environmentID)
}

// History returns a variable's prior values, newest first, never a secret's plaintext or
// ciphertext.
func (r *EnvironmentsRepo) History(variableID string) ([]model.VariableHistoryEntry, error) {
	return r.table().history(r.db, r.Dialect, variableID)
}

// SecretRefOf names the secret a variable row points at; called only after the reveal service
// authorized.
func (r *EnvironmentsRepo) SecretRefOf(variableID string) (string, error) {
	return r.table().secretRefOf(r.db, r.Dialect, variableID)
}

// RevealHistoryValue decrypts one history entry's sealed value; the reveal service gates the call.
func (r *EnvironmentsRepo) RevealHistoryValue(historyID string) (string, error) {
	return r.table().revealHistory(r.db, r.Dialect, r.cipher, historyID)
}
