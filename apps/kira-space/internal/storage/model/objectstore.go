package model

// ObjectDownloadRequest is built by the data-op dispatcher from a decoded NodePath and destPath, an
// absolute local path from the save dialog.
type ObjectDownloadRequest struct {
	Path     NodePath
	DestPath string
}

// ObjectTransferResult reports the bytes one transfer moved.
type ObjectTransferResult struct {
	Bytes int64 `json:"bytes"`
}
