package model

// constraintTypes is the closed set of constraint types.
var constraintTypes = map[string]bool{
	"primaryKey": true, "unique": true, "foreignKey": true, "check": true, "exclusion": true,
}

// ValidConstraintType reports a known constraint type.
func ValidConstraintType(v string) bool { return constraintTypes[v] }

// ConstraintMeta is one table constraint.
type ConstraintMeta struct {
	Name string `json:"name"`
	Type string `json:"type"`
	// Definition is the engine's own text (pg_get_constraintdef(), MariaDB's CHECK_CLAUSE / key
	// columns), rendered verbatim.
	Definition string `json:"definition"`
}

// DocumentSchemaMeta is a collection's schema validator; null for SQL engines.
type DocumentSchemaMeta struct {
	Validator        *string `json:"validator"`
	IsJSONSchema     bool    `json:"isJsonSchema"`
	ValidationLevel  *string `json:"validationLevel"`
	ValidationAction *string `json:"validationAction"`
}

// DefinitionSectionRow is one row of a definition section.
type DefinitionSectionRow struct {
	Name   string  `json:"name"`
	Value  string  `json:"value"`
	Detail *string `json:"detail"`
}

// DefinitionSection is one titled block of rows.
type DefinitionSection struct {
	Title string                 `json:"title"`
	Rows  []DefinitionSectionRow `json:"rows"`
}

// ObjectDefinition is what an adapter reports about one object.
type ObjectDefinition struct {
	Path          string           `json:"path"` // encoded NodePath, the L1 cache key's second part
	Kind          string           `json:"kind"`
	QualifiedName string           `json:"qualifiedName"`
	Language      string           `json:"language"` // "sql" | "json"
	Statements    []string         `json:"statements"`
	Origin        string           `json:"origin"` // "server" | "composed"
	Notes         []string         `json:"notes"`
	Constraints   []ConstraintMeta `json:"constraints"`
	// DocumentSchema is nil for every SQL engine.
	DocumentSchema *DocumentSchemaMeta `json:"documentSchema"`
	// Sections is [] for postgres/mariadb/mongo.
	Sections    []DefinitionSection `json:"sections"`
	GeneratedAt string              `json:"generatedAt"` // ISO-8601, stamped by the adapter
}

// definitionLanguages and definitionOrigins are the closed sets of those two fields.
var (
	definitionLanguages = map[string]bool{"sql": true, "json": true}
	definitionOrigins   = map[string]bool{"server": true, "composed": true}
)

// ValidateObjectDefinition checks the closed sets; nil Sections/Notes/Constraints become []
// first.
func ValidateObjectDefinition(def *ObjectDefinition) bool {
	if def.Notes == nil {
		def.Notes = []string{}
	}
	if def.Constraints == nil {
		def.Constraints = []ConstraintMeta{}
	}
	if def.Sections == nil {
		def.Sections = []DefinitionSection{}
	}

	if !ValidNodeKind(def.Kind) {
		return false
	}
	if !definitionLanguages[def.Language] {
		return false
	}
	if !definitionOrigins[def.Origin] {
		return false
	}
	if len(def.Statements) < 1 { // zod's .min(1) — statements is never empty
		return false
	}
	for _, c := range def.Constraints {
		if !ValidConstraintType(c.Type) {
			return false
		}
	}
	return true
}
