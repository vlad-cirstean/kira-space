package model

// MobileDevice is mobile_devices' public projection, the Mobile access list row; like GitClient it
// has no token_hash/token_salt.
type MobileDevice struct {
	ID         string `json:"id"`
	Label      string `json:"label"`
	UserAgent  string `json:"userAgent"`
	CreatedAt  int64  `json:"createdAt"`
	LastSeenAt int64  `json:"lastSeenAt"`
	LastIP     string `json:"lastIp"`
	RevokedAt  *int64 `json:"revokedAt"`
	// ExpiresAt is epoch ms; the phone must pair again after it.
	ExpiresAt int64 `json:"expiresAt"`
	// CanWrite and CanAgentInput are the two desktop-granted permissions.
	CanWrite      bool `json:"canWrite"`
	CanAgentInput bool `json:"canAgentInput"`
}
