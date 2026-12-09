package model

import "fmt"

// VariableScope names a row's owner: the table the row was read from, never stored.
type VariableScope string

const (
	VariableScopeCollection  VariableScope = "collection"
	VariableScopeEnvironment VariableScope = "environment"
)

// Color is a user-assigned value from Studio's palette (palette.Valid), never derived; 'none' is
// the default.
type Environment struct {
	ID          string `json:"id"`
	Name        string `json:"name"`
	SortOrder   int    `json:"sortOrder"`
	IsActive    bool   `json:"isActive"`
	Description string `json:"description"`
	Color       string `json:"color"`
	// File is the environment file's name in the environments folder; "" before projection.
	File string `json:"file"`
}

// Value is empty when IsSecret: the encrypted column is no field here, so lists never return
// plaintext or ciphertext.
type Variable struct {
	ID          string        `json:"id"`
	Scope       VariableScope `json:"scope"`
	OwnerID     string        `json:"ownerId"`
	Name        string        `json:"name"`
	Value       string        `json:"value"`
	IsSecret    bool          `json:"isSecret"`
	SortOrder   int           `json:"sortOrder"`
	Description string        `json:"description"`
	// SecretSet is true when a secret row has a sealed value; never the value.
	SecretSet bool `json:"secretSet"`
	// SecretRef is the secret name a secret row points at; server side only, never on the wire.
	SecretRef string `json:"-"`
}

// VariableHistoryEntry is one variable history list row, no secret column;
// environments.Service.RevealHistory alone reveals.
type VariableHistoryEntry struct {
	ID         string `json:"id"`
	VariableID string `json:"variableId"`
	Value      string `json:"value"`
	IsSecret   bool   `json:"isSecret"`
	RecordedAt string `json:"recordedAt"`
}

// Validate checks what SQL cannot: a non-empty name.
func (v Variable) Validate() error {
	if v.Name == "" {
		return fmt.Errorf("model: variable: name is required")
	}
	return nil
}
