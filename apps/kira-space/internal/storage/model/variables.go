package model

import "fmt"

// VariableScope says which owner a row belongs to; computed on scan from which foreign key is non-null, never stored.
type VariableScope string

const (
	VariableScopeCollection  VariableScope = "collection"
	VariableScopeEnvironment VariableScope = "environment"
)

// Color is a user-assigned value from the same palette Studio's connections use (palette.Valid),
// never derived; 'none' is the default.
type Environment struct {
	ID          string `json:"id"`
	Name        string `json:"name"`
	SortOrder   int    `json:"sortOrder"`
	IsActive    bool   `json:"isActive"`
	Description string `json:"description"`
	Color       string `json:"color"`
	// File is the environment file's name in the api folder, "" before the file is projected.
	File string `json:"file"`
}

// Value is empty whenever IsSecret and the encrypted-secret column is not a field here, so the list never returns plaintext or ciphertext by type.
type Variable struct {
	ID          string        `json:"id"`
	Scope       VariableScope `json:"scope"`
	OwnerID     string        `json:"ownerId"`
	Name        string        `json:"name"`
	Value       string        `json:"value"`
	IsSecret    bool          `json:"isSecret"`
	SortOrder   int           `json:"sortOrder"`
	Description string        `json:"description"`
	// SecretSet is true for a secret row whose sealed value exists; never the value itself.
	SecretSet bool `json:"secretSet"`
}

// VariableHistoryEntry is one api_variable_history row's list projection, with no secret column; apivars.Service.RevealHistory is the only path to a secret's plaintext.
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
