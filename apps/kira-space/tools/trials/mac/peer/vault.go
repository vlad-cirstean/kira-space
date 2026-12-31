package main

import (
	"fmt"

	"github.com/kirathecat/kira-studio/internal/secrets"
	"github.com/kirathecat/kira-studio/internal/sqlitex"
)

// vault puts values sealed by the app's cipher, under the public development key, into every sealed
// column of an already filled database. It prints how many it sealed.
func vault(path string) error {
	db, err := sqlitex.Open(path)
	if err != nil {
		return err
	}
	defer db.Close()
	c := secrets.NewInsecure(true)
	sealed := 0
	seal := func(scope secrets.Scope) (string, error) {
		sealed++
		return c.Encrypt(scope, fmt.Sprintf("value %d of %s", sealed, scope))
	}
	if _, err := db.Exec(`DELETE FROM secret_values`); err != nil {
		return err
	}
	for _, scope := range []secrets.Scope{
		secrets.ScopeConnection, secrets.ScopeConnectionURI, secrets.ScopeVariable,
		secrets.ScopeScriptParam, secrets.ScopeAgentCredential, secrets.ScopeRunMask,
	} {
		value, err := seal(scope)
		if err != nil {
			return err
		}
		if _, err := db.Exec(`INSERT INTO secret_values (scope, owner, name, value, updated_ms) VALUES (?, 'o', 'n', ?, 0)`,
			string(scope), value); err != nil {
			return err
		}
	}
	for _, target := range []struct {
		update string
		scope  secrets.Scope
	}{
		{`UPDATE connections SET mask_correlation_key = ?`, secrets.ScopeMaskKey},
		{`UPDATE api_variable_history SET is_secret = 1, value = '', secret_value = ?`, secrets.ScopeVariableHistory},
		{`UPDATE environment_variable_history SET is_secret = 1, value = '', secret_value = ?`, secrets.ScopeVariableHistory},
	} {
		value, err := c.Encrypt(target.scope, "shared")
		if err != nil {
			return err
		}
		res, err := db.Exec(target.update, value)
		if err != nil {
			return fmt.Errorf("%s: %w", target.update, err)
		}
		n, err := res.RowsAffected()
		if err != nil {
			return err
		}
		if n == 0 {
			return fmt.Errorf("%s: no rows", target.update)
		}
		sealed += int(n)
	}
	fmt.Println(sealed)
	return nil
}
