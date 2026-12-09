package model

// AdeTrackedItem is one ade_tracked_items row: what the user last saw and the latest observation.
type AdeTrackedItem struct {
	TaskID      string
	ItemKey     string
	Kind        string
	SeenJSON    string
	CurrentJSON string
	SeenAt      int64
	ObservedAt  int64
	ChangedAt   int64
}

// AdeTrackedKey identifies one tracked item.
type AdeTrackedKey struct {
	TaskID  string
	ItemKey string
}

// AdeTrackedObservation is one item's snapshot read by an update pass.
type AdeTrackedObservation struct {
	TaskID, ItemKey, Kind, Snap string
}
