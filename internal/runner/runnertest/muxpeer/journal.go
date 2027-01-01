package main

import (
	"encoding/hex"
	"encoding/json"
	"errors"
	"io"
	"os"

	"github.com/kirathecat/kira-studio/internal/runner/journal"
)

type journalRecord struct {
	Kind    uint8  `json:"kind"`
	Seq     uint64 `json:"seq"`
	Payload string `json:"payload"`
}

type journalReport struct {
	OutputCorrupt bool            `json:"outputCorrupt"`
	EventsCorrupt bool            `json:"eventsCorrupt"`
	Records       []journalRecord `json:"records"`
}

// readJournal recovers and reads a folder the Rust journal wrote, prints what it holds, then
// appends a line record for the Rust side to read back.
func readJournal(dir string, segment, retain int64) (err error) {
	s, err := journal.OpenSession(dir, journal.SessionOptions{SegmentSize: segment, OutputRetain: retain, SyncInterval: -1})
	if err != nil {
		return err
	}
	defer func() { err = errors.Join(err, s.Close()) }()
	r, err := s.Read(1)
	if err != nil {
		return err
	}
	defer func() { err = errors.Join(err, r.Close()) }()
	rec := s.Recovery()
	report := journalReport{OutputCorrupt: rec.Output.Corrupt, EventsCorrupt: rec.Events.Corrupt}
	for {
		next, err := r.Next()
		if errors.Is(err, io.EOF) {
			break
		}
		if err != nil {
			return err
		}
		report.Records = append(report.Records, journalRecord{
			Kind: uint8(next.Kind), Seq: next.Seq, Payload: hex.EncodeToString(next.Payload),
		})
	}
	if _, err := s.Append(journal.KindLine, []byte("from go")); err != nil {
		return err
	}
	if err := s.Sync(); err != nil {
		return err
	}
	return json.NewEncoder(os.Stdout).Encode(report)
}
