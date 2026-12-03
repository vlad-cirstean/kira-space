package model

// ResolvedConnectionConfig is built by internal/connections' resolve(); it is the one shape carrying a secret (Password) and must never cross to the renderer.
type ResolvedConnectionConfig struct {
	ID        string         `json:"id"`
	Name      string         `json:"name"`
	Kind      string         `json:"kind"`
	Color     string         `json:"color"`
	Mode      string         `json:"mode"`
	ReadOnly  bool           `json:"readOnly"`
	Host      *string        `json:"host"`
	Port      *int           `json:"port"`
	Database  *string        `json:"database"`
	Username  *string        `json:"username"`
	URI       *string        `json:"uri"`
	Options   map[string]any `json:"options"`
	SortOrder int            `json:"sortOrder"`
	CreatedAt string         `json:"createdAt"`
	UpdatedAt string         `json:"updatedAt"`
	Password  *string        `json:"password"`
}
