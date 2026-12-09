package repos

import (
	"database/sql"
	"errors"
	"fmt"

	"github.com/kirathecat/kira-studio/internal/kiraschema"
	"github.com/kirathecat/kira-studio/internal/secrets"
	"github.com/kirathecat/kira-studio/internal/sqlb"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// ErrNoVariableRow marks a variable or history id that is not in the repo's tables.
var ErrNoVariableRow = errors.New("no such row")

// varTable names one variable table, its history table and the secret namespace its rows use, so
// collection and environment variables share their reads.
type varTable struct {
	scope                                                                model.VariableScope
	table, owner, id, name, sortOrder, isSecret, value, desc, secretRef string
	secretOwner                                                          string
	histTable, histID, histVariable, histValue, histSecret, histAt       string
	histSealed                                                           string
}

func (t varTable) list(db *sql.DB, d sqlb.Dialect, ownerID string) ([]model.Variable, error) {
	if ownerID == "" {
		return nil, fmt.Errorf("repos/variables: ownerId is required")
	}
	sv := kiraschema.SecretValues
	secretSet := "EXISTS (SELECT 1 FROM " + sv.Table + " WHERE " + sv.Scope + " = '" + string(secrets.ScopeVariable) + "' AND " +
		sv.Owner + " = '" + t.secretOwner + "' AND " + sv.Name + " = " + t.table + "." + t.secretRef + ")"
	sb := d.Select(t.id, t.name, t.value, t.isSecret, t.sortOrder, t.desc, secretSet, "COALESCE("+t.secretRef+", '')").From(t.table)
	sb.Where(sb.Equal(t.owner, ownerID)).OrderBy(t.sortOrder, t.name)
	rows, err := sqlb.Query(db, sb)
	if err != nil {
		return nil, fmt.Errorf("repos/variables: query %s: %w", t.scope, err)
	}
	defer rows.Close()

	out := []model.Variable{}
	for rows.Next() {
		v := model.Variable{Scope: t.scope, OwnerID: ownerID}
		var isSecret, secretSet int
		if err := rows.Scan(&v.ID, &v.Name, &v.Value, &isSecret, &v.SortOrder, &v.Description, &secretSet, &v.SecretRef); err != nil {
			return nil, fmt.Errorf("repos/variables: scan variable: %w", err)
		}
		v.IsSecret = isSecret != 0
		v.SecretSet = v.IsSecret && secretSet != 0
		out = append(out, v)
	}
	if err := rows.Err(); err != nil {
		return nil, fmt.Errorf("repos/variables: variable rows: %w", err)
	}
	return out, nil
}

func (t varTable) history(db *sql.DB, d sqlb.Dialect, variableID string) ([]model.VariableHistoryEntry, error) {
	sb := d.Select(t.histID, t.histVariable, t.histValue, t.histSecret, t.histAt).From(t.histTable)
	sb.Where(sb.Equal(t.histVariable, variableID)).OrderBy(t.histAt+" DESC", sqlb.RowID+" DESC")
	rows, err := sqlb.Query(db, sb)
	if err != nil {
		return nil, fmt.Errorf("repos/variables: query history: %w", err)
	}
	defer rows.Close()

	out := []model.VariableHistoryEntry{}
	for rows.Next() {
		var (
			e        model.VariableHistoryEntry
			isSecret int
		)
		if err := rows.Scan(&e.ID, &e.VariableID, &e.Value, &isSecret, msISO(&e.RecordedAt)); err != nil {
			return nil, fmt.Errorf("repos/variables: scan history entry: %w", err)
		}
		e.IsSecret = isSecret != 0
		out = append(out, e)
	}
	if err := rows.Err(); err != nil {
		return nil, fmt.Errorf("repos/variables: history rows: %w", err)
	}
	return out, nil
}

// secretRefOf names the secret a variable row points at; a non-secret row is an error.
func (t varTable) secretRefOf(db *sql.DB, d sqlb.Dialect, variableID string) (string, error) {
	var isSecret int
	var ref sql.NullString
	sb := d.Select(t.isSecret, t.secretRef).From(t.table)
	sb.Where(sb.Equal(t.id, variableID))
	err := sqlb.QueryRow(db, sb).Scan(&isSecret, &ref)
	if errors.Is(err, sql.ErrNoRows) {
		return "", fmt.Errorf("repos/variables: no variable %s: %w", variableID, ErrNoVariableRow)
	}
	if err != nil {
		return "", fmt.Errorf("repos/variables: read variable %s: %w", variableID, err)
	}
	if isSecret == 0 || !ref.Valid || ref.String == "" {
		return "", fmt.Errorf("repos/variables: variable %s is not a secret", variableID)
	}
	return ref.String, nil
}

// revealHistory decrypts one history entry's sealed value; the reveal service gates the call.
func (t varTable) revealHistory(db *sql.DB, d sqlb.Dialect, cipher Cipher, historyID string) (string, error) {
	var isSecret int
	var sealed sql.NullString
	sb := d.Select(t.histSecret, t.histSealed).From(t.histTable)
	sb.Where(sb.Equal(t.histID, historyID))
	err := sqlb.QueryRow(db, sb).Scan(&isSecret, &sealed)
	if errors.Is(err, sql.ErrNoRows) {
		return "", fmt.Errorf("repos/variables: no history entry %s: %w", historyID, ErrNoVariableRow)
	}
	if err != nil {
		return "", fmt.Errorf("repos/variables: read history entry %s: %w", historyID, err)
	}
	if isSecret == 0 || !sealed.Valid {
		return "", fmt.Errorf("repos/variables: history entry %s is not a secret", historyID)
	}
	plain, err := cipher.Decrypt(secrets.ScopeVariableHistory, sealed.String)
	if err != nil {
		return "", fmt.Errorf("repos/variables: decrypt history entry %s: %w", historyID, err)
	}
	return plain, nil
}
