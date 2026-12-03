package gitsearch

import "strings"

// Field mirrors the wire's SearchMatchField: the seven commit-side members of git-core's SearchField (the ref scope is resolved client-side).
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

// CommitFields is every field a commit can be searched on. Body is "" for records from the client-side scan,
// which holds no bodies; only the tail scan supplies a real one.
type CommitFields struct {
	SHA            string
	Subject        string
	Body           string
	AuthorName     string
	AuthorEmail    string
	CommitterName  string
	CommitterEmail string
}

// MatchFields is an OR over seven tests, returned in matcher.ts's SearchField order (subject, body, authorName,
// authorEmail, committerName, committerEmail, sha). The empty-body guard stops a pattern matching "" (`x*`) from hitting body on every commit.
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
