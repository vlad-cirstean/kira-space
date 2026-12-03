package model

// ObjectDownloadRequest is built by the data-op dispatcher from a decoded NodePath plus the wire's destPath; DestPath is an absolute local path from the save dialog.
type ObjectDownloadRequest struct {
	Path     NodePath
	DestPath string
}

// ObjectTransferResult is domain/objectStore.ts's ObjectTransferResult.
type ObjectTransferResult struct {
	Bytes int64 `json:"bytes"`
}
