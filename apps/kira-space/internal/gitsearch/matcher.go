package gitsearch

import "strings"

// Field mirrors the wire's SearchMatchField exactly — the seven commit-side members of git-core's
// own nine-member SearchField (no refName, no tagAnnotation: those are the ref scope, resolved
// entirely client-side and never reaching this package).
type Field string

const (
	FieldSubject        Field = "subject"
	FieldBody           Field = "body"
	FieldAuthorName     Field = "authorName"
	FieldAuthorEmail    Field = "authorEmail"
	FieldCommitterName  Field = "committerName"
	FieldCommitterEmail Field = "committerEmail"
	FieldSHA            Field = "sha"
)

// CommitFields is every field a commit can be searched on. Body is "" for a record the loaded
// store's own client-side scan could ever produce (it holds no commit bodies at all); only this
// package's own tail scan ever supplies a real one, from ScanRecord.Body.
type CommitFields struct {
	SHA            string
	Subject        string
	Body           string
	AuthorName     string
	AuthorEmail    string
	CommitterName  string
	CommitterEmail string
}

// MatchFields is a straight OR over seven tests, the AND-across-categories semantics
// `git log --grep --author` would give being exactly what upstream probe 1 rules out. Returns every
// field that matched, not a boolean. The first matcher error (timeout, stack limit) is returned.
//
// The ORDER of the returned slice is a contract: it matches matcher.ts's SearchField order, which
// the client renders — subject, body, authorName, authorEmail, committerName, committerEmail, sha.
//
// The empty-body guard is deliberate: a regex-mode pattern that matches "" (e.g. `x*`) reports
// subject and not body on a body-less commit, never a spurious body hit on every commit.
func (m *Matcher) MatchFields(f CommitFields) ([]Field, error) {
	var hits []Field
	for _, t := range [...]struct {
		field Field
		text  string
		skip  bool
	}{
		{FieldSubject, f.Subject, false},
		{FieldBody, f.Body, f.Body == ""},
		{FieldAuthorName, f.AuthorName, false},
		{FieldAuthorEmail, f.AuthorEmail, false},
		{FieldCommitterName, f.CommitterName, false},
		{FieldCommitterEmail, f.CommitterEmail, false},
	} {
		if t.skip {
			continue
		}
		ok, err := m.matchText(t.text)
		if err != nil {
			return nil, err
		}
		if ok {
			hits = append(hits, t.field)
		}
	}
	if m.shaPrefix != "" && strings.HasPrefix(strings.ToLower(f.SHA), m.shaPrefix) {
		hits = append(hits, FieldSHA)
	}
	return hits, nil
}
