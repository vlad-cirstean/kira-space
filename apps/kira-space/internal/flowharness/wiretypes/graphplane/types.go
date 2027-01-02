// Package graphplane is the test copy of the wire types of apps/kira-space/internal/graphplane.
package graphplane

import (
	"encoding/json"
)

type InFrame struct {
	T         string          `json:"t"`
	ID        int             `json:"id"`
	WindowKey string          `json:"windowKey"`
	Params    json.RawMessage `json:"params"`
	Credit    int             `json:"credit"`
	N         int             `json:"n"`
}

type WireError struct {
	Code    string `json:"code"`
	Message string `json:"message"`
}

type OutHeader struct {
	T     string          `json:"t"`
	ID    int             `json:"id"`
	Chunk json.RawMessage `json:"chunk,omitempty"`
	Error *WireError      `json:"error,omitempty"`
}
