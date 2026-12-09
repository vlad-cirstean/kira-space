package repos

import (
	"database/sql"

	"github.com/kirathecat/kira-studio/internal/kiraschema"
	"github.com/kirathecat/kira-studio/internal/sqlb"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// apiSecretOwner repeats apifiles.SecretOwner, since apifiles imports this package's model.
const apiSecretOwner = "api"

// VariablesRepo reads the collection variables the api config files project; apifiles.Store writes
// them.
type VariablesRepo struct {
	db      *sql.DB
	cipher  Cipher
	Dialect sqlb.Dialect
}

// NewVariables takes the cipher that opens a history entry's sealed value.
func NewVariables(db *sql.DB, cipher Cipher) *VariablesRepo {
	return &VariablesRepo{db: db, cipher: cipher}
}

func (r *VariablesRepo) table() varTable {
	c, h := kiraschema.APIVariables, kiraschema.APIVariableHistory
	return varTable{
		scope: model.VariableScopeCollection, table: c.Table, owner: c.CollectionID, id: c.ID, name: c.Name, sortOrder: c.SortOrder,
		isSecret: c.IsSecret, value: c.Value, desc: c.Description, secretRef: c.SecretRef, secretOwner: apiSecretOwner,
		histTable: h.Table, histID: h.ID, histVariable: h.VariableID, histValue: h.Value, histSecret: h.IsSecret, histAt: h.RecordedAt,
		histSealed: h.SecretValue,
	}
}

// List returns one collection's variables, ordered dense by sort_order.
func (r *VariablesRepo) List(collectionID string) ([]model.Variable, error) {
	return r.table().list(r.db, r.Dialect, collectionID)
}

// History returns a variable's prior values, newest first, never a secret's plaintext or
// ciphertext.
func (r *VariablesRepo) History(variableID string) ([]model.VariableHistoryEntry, error) {
	return r.table().history(r.db, r.Dialect, variableID)
}

// SecretRefOf names the secret a variable row points at; called only after the reveal service
// authorized.
func (r *VariablesRepo) SecretRefOf(variableID string) (string, error) {
	return r.table().secretRefOf(r.db, r.Dialect, variableID)
}

// RevealHistoryValue decrypts one history entry's sealed value; the reveal service gates the call.
func (r *VariablesRepo) RevealHistoryValue(historyID string) (string, error) {
	return r.table().revealHistory(r.db, r.Dialect, r.cipher, historyID)
}
