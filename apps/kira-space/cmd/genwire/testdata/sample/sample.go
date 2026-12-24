// Package sample has one field per row of the generator's type table.
package sample

import (
	"encoding/json"
	"time"
)

type Level string

const (
	LevelLow  Level = "low"
	LevelHigh Level = "high-ish"
)

type Plain string

type State int

const (
	StateIdle State = iota
	StateBusy
)

type Inner struct {
	A string `json:"a"`
}

type Embedded struct {
	Shared string `json:"shared"`
}

type Promoted struct {
	Deep string `json:"deep"`
}

// Draft is only ever written by the UI.
type Draft struct {
	Name string `json:"name"`
}

type Node struct {
	Next *Node `json:"next"`
}

type Row struct {
	Embedded
	*Promoted
	Pointer  *Inner           `json:"pointer"`
	Optional *string          `json:"optional,omitempty"`
	Slice    []int            `json:"slice"`
	Nullable []int            `json:"nullable" genwire:"nullable"`
	Map      map[string]int   `json:"map,omitempty"`
	Lists    map[string][]int `json:"lists"`
	Flag     bool             `json:"flag,omitempty"`
	Count    int64            `json:"count"`
	Size     uint64           `json:"size"`
	Level    Level            `json:"level"`
	Plain    Plain            `json:"plain"`
	State    State            `json:"state"`
	At       time.Time        `json:"at"`
	Free     any              `json:"free"`
	Raw      json.RawMessage  `json:"raw"`
	Bytes    []byte           `json:"bytes"`
	Type     string           `json:"type"`
	Anon     struct {
		B string `json:"b"`
	} `json:"anon"`
	Nothing struct{} `json:"nothing"`
	Tree    Node     `json:"tree"`
	Hidden  string   `json:"-"`
	private string
}
