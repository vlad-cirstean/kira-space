package keptvars

import (
	"bytes"
	"encoding/base64"
	"encoding/json"
	"net/url"
	"sort"
	"strings"
)

// encodedFormsMin is the length from which encoded forms are masked: shorter values over-mask text.
const encodedFormsMin = 8

// SecretText is a value's wire text: a string as is, other JSON as its literal.
func SecretText(e Entry) string {
	if e.Type == "string" {
		var s string
		if json.Unmarshal(e.Value, &s) == nil {
			return s
		}
	}
	return string(e.Value)
}

// SecretTexts lists every text a secret may show as, including each leaf of arrays and objects.
func SecretTexts(e Entry) []string {
	var out []string
	add := func(t string) {
		if t != "" {
			out = append(out, t)
		}
	}
	switch e.Type {
	case "string":
		add(SecretText(e))
		return out
	case "array", "object":
		add(string(e.Value))
		dec := json.NewDecoder(bytes.NewReader(e.Value))
		dec.UseNumber()
		var v any
		if dec.Decode(&v) == nil {
			leaves(v, add)
		}
		return out
	case "null":
		return nil
	}
	add(string(e.Value))
	return out
}

func leaves(v any, add func(string)) {
	switch t := v.(type) {
	case string:
		add(t)
	case json.Number:
		add(t.String())
	case []any:
		for _, x := range t {
			leaves(x, add)
		}
	case map[string]any:
		for _, x := range t {
			leaves(x, add)
		}
	}
}

// forms lists the spellings of text a server may echo back.
func forms(text string) []string {
	if text == "" {
		return nil
	}
	out := []string{text}
	add := func(f string) {
		for _, o := range out {
			if o == f {
				return
			}
		}
		out = append(out, f)
	}
	if b, err := json.Marshal(text); err == nil {
		add(string(b[1 : len(b)-1]))
	}
	if len(text) >= encodedFormsMin {
		add(url.QueryEscape(text))
		add(url.PathEscape(text))
		add(base64.StdEncoding.EncodeToString([]byte(text)))
		add(base64.RawURLEncoding.EncodeToString([]byte(text)))
	}
	return out
}

// Spellings lists the forms a server may echo text in: raw and JSON-escaped; from 8 bytes also
// query, path, base64 std and raw-URL.
func Spellings(text string) []string { return forms(text) }

// SortPairs merges strings.Replacer old/new pair lists, longest old first (stable), so a shorter
// pattern cannot shadow a longer one; an odd tail is dropped; nil when empty.
func SortPairs(lists ...[]string) []string {
	type pair struct{ old, new string }
	var ps []pair
	for _, l := range lists {
		for i := 0; i+1 < len(l); i += 2 {
			ps = append(ps, pair{l[i], l[i+1]})
		}
	}
	if len(ps) == 0 {
		return nil
	}
	sort.SliceStable(ps, func(i, j int) bool { return len(ps[i].old) > len(ps[j].old) })
	out := make([]string, 0, 2*len(ps))
	for _, p := range ps {
		out = append(out, p.old, p.new)
	}
	return out
}

// SecretPairs maps each secret form to {{secret.<name>}}, longest first so a prefix cannot shadow
// another.
func SecretPairs(entries []Entry) []string {
	var out []string
	for _, e := range entries {
		ref := "{{secret." + e.Name + "}}"
		for _, t := range SecretTexts(e) {
			for _, f := range forms(t) {
				out = append(out, f, ref)
			}
		}
	}
	return SortPairs(out)
}

// SecretReplacer maps every form of the entries' values to {{secret.<name>}}; nil without entries.
func SecretReplacer(entries []Entry) *strings.Replacer {
	pairs := SecretPairs(entries)
	if len(pairs) == 0 {
		return nil
	}
	return strings.NewReplacer(pairs...)
}

// SecretRaw lists the raw texts of the values (leaves included), for maskers matching values only.
func SecretRaw(entries []Entry) []string {
	out := make([]string, 0, len(entries))
	for _, e := range entries {
		out = append(out, SecretTexts(e)...)
	}
	return out
}
