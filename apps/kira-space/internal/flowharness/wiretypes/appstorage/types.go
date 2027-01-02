// Package appstorage is the test copy of the wire types of internal/appstorage.
package appstorage

type WindowBounds struct {
	X      float64 `json:"x"`
	Y      float64 `json:"y"`
	Width  float64 `json:"width"`
	Height float64 `json:"height"`
}

type WindowRecord struct {
	Key    string        `json:"key"`
	Order  int           `json:"order"`
	Bounds *WindowBounds `json:"bounds"`
}
