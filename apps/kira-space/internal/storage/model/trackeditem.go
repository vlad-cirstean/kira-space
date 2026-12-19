package model

// AdeTrackedItem is one ade_tracked_items row: the latest change request snapshot of a task branch.
type AdeTrackedItem struct {
	TaskID      string
	ItemKey     string
	CurrentJSON string
}

// AdeTrackedKey identifies one tracked item.
type AdeTrackedKey struct {
	TaskID  string
	ItemKey string
}

// AdeTrackedObservation is one item's snapshot read by a watcher pass.
type AdeTrackedObservation struct {
	TaskID, ItemKey, Snap string
}
