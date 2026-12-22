// Package unsupported holds a field with no Rust mapping.
package unsupported

type Inner struct {
	Done chan int `json:"done"`
}

type Row struct {
	Items []Inner `json:"items"`
}
