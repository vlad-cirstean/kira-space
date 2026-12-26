package mask

import (
	"encoding/json"
	"errors"
	"slices"
	"strconv"
	"strings"
	"time"

	"go.mongodb.org/mongo-driver/v2/bson"
)

// errNotDocument carries no input text: the caller shows it next to a value it must not leak.
var errNotDocument = errors.New("mask: not a complete extended-JSON document")

// Document masks a canonical extended-JSON document and returns it in the same form. A rule without
// a dot matches a field of that name at any depth; a dotted rule matches that path from the root,
// array indexes not counted. An error means the caller must withhold the whole document.
func (s Set) Document(body string) (string, error) {
	// A cut body can leave a valid prefix followed by junk, which the parser below would accept.
	if !json.Valid([]byte(body)) {
		return "", errNotDocument
	}
	var doc bson.D
	if err := bson.UnmarshalExtJSON([]byte(body), true, &doc); err != nil {
		return "", errNotDocument
	}
	out, err := bson.MarshalExtJSON(s.maskFields(doc, nil), true, false)
	if err != nil {
		return "", errNotDocument
	}
	return string(out), nil
}

// DocumentID masks the extended-JSON text of one _id value, as a document page lists it; "" stays.
func (s Set) DocumentID(id string) (string, error) {
	if id == "" {
		return "", nil
	}
	const open = `{"_id":`
	out, err := s.Document(open + id + "}")
	if err != nil || !strings.HasPrefix(out, open) {
		return "", errNotDocument
	}
	return strings.TrimSuffix(out[len(open):], "}"), nil
}

// PathUse reports how a dotted field path meets the rules: masked when a rule covers the field
// itself, below when the path goes on into a masked field. A numeric segment can be an array index,
// which rules do not count, so the path is checked both with and without them.
func (s Set) PathUse(path string) (masked, below bool) {
	segments := strings.Split(path, ".")
	names := slices.DeleteFunc(slices.Clone(segments), isIndex)
	for _, list := range [][]string{segments, names} {
		var at []string
		for i, segment := range list {
			var matched bool
			at, _, matched = s.matchKey(at, segment)
			switch {
			case !matched:
			case i == len(list)-1:
				masked = true
			default:
				below = true
			}
		}
	}
	return masked, below
}

// Holds reports whether a top-level field is masked or a dotted rule reaches into it.
func (s Set) Holds(field string) bool {
	if masked, _ := s.PathUse(field); masked {
		return true
	}
	prefix := strings.ToLower(field) + "."
	for name := range s.Rules {
		if strings.HasPrefix(name, prefix) {
			return true
		}
	}
	return false
}

// HasPlain reports a rule naming a field without a path: it masks that name at any depth.
func (s Set) HasPlain() bool {
	for name := range s.Rules {
		if !strings.Contains(name, ".") {
			return true
		}
	}
	return false
}

func isIndex(segment string) bool {
	_, err := strconv.ParseUint(segment, 10, 64)
	return err == nil
}

func (s Set) maskFields(doc bson.D, path []string) bson.D {
	out := make(bson.D, len(doc))
	for i, e := range doc {
		child, rule, matched := s.matchKey(path, e.Key)
		if matched {
			out[i] = bson.E{Key: e.Key, Value: s.maskMatched(rule, e.Value)}
		} else {
			out[i] = bson.E{Key: e.Key, Value: s.maskWithin(e.Value, child)}
		}
	}
	return out
}

// matchKey extends path by key, split at its own dots, and folds every rule that matches a
// segment's name or the path up to it.
func (s Set) matchKey(path []string, key string) (child []string, rule Rule, matched bool) {
	child = path[:len(path):len(path)]
	add := func(name string) {
		r, ok := s.Rules[name]
		switch {
		case !ok:
		case matched:
			rule = Stricter(rule, r)
		default:
			rule, matched = r, true
		}
	}
	for segment := range strings.SplitSeq(strings.ToLower(key), ".") {
		child = append(child, segment)
		add(segment)
		if len(child) > 1 {
			add(strings.Join(child, "."))
		}
	}
	return child, rule, matched
}

// maskWithin walks an unmatched value for matching fields below it.
func (s Set) maskWithin(value any, path []string) any {
	switch v := value.(type) {
	case bson.D:
		return s.maskFields(v, path)
	case bson.A:
		out := make(bson.A, len(v))
		for i, item := range v {
			out[i] = s.maskWithin(item, path)
		}
		return out
	case bson.CodeWithScope:
		v.Scope = s.maskWithin(v.Scope, path)
		return v
	default:
		return value
	}
}

// maskMatched masks a scalar or each scalar of an array; anything holding names or structure is
// redacted whole.
func (s Set) maskMatched(r Rule, value any) any {
	items, isArray := value.(bson.A)
	if !isArray {
		return s.maskScalar(r, value)
	}
	for _, item := range items {
		switch item.(type) {
		case bson.D, bson.A:
			return redactLiteral
		}
	}
	out := make(bson.A, len(items))
	for i, item := range items {
		out[i] = s.maskScalar(r, item)
	}
	return out
}

func (s Set) maskScalar(r Rule, value any) any {
	var text string
	switch v := value.(type) {
	case nil, bson.Null:
		return value
	case string:
		text = v
	case bool:
		text = strconv.FormatBool(v)
	case int32:
		text = strconv.FormatInt(int64(v), 10)
	case int64:
		text = strconv.FormatInt(v, 10)
	case float64:
		text = strconv.FormatFloat(v, 'f', -1, 64)
	case bson.Decimal128:
		text = v.String()
	case bson.ObjectID:
		text = v.Hex()
	case bson.DateTime:
		text = v.Time().UTC().Format(time.RFC3339Nano)
	default:
		return redactLiteral
	}
	masker := s.Masker
	if masker == nil {
		masker = New(nil)
	}
	return masker.Apply(r, text)
}
