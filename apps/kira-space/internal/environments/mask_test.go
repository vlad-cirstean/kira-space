package environments

import (
	"encoding/base64"
	"encoding/json"
	"net/url"
	"testing"
)

func TestReplacerPairsSpellingsAndOrder(t *testing.T) {
	const long = "tok \"q\"/x+y=z 99"
	j, _ := json.Marshal(long)
	longForms := []string{
		long, string(j[1 : len(j)-1]), url.QueryEscape(long), url.PathEscape(long),
		base64.StdEncoding.EncodeToString([]byte(long)), base64.RawURLEncoding.EncodeToString([]byte(long)),
	}
	a := UsedSecret{Name: "a", Rendered: long, Placeholder: "{{a}}"}
	for _, f := range longForms {
		if got := Replacer([]UsedSecret{a}).Replace("x " + f + " y"); got != "x {{a}} y" {
			t.Errorf("long secret spelling %q masked as %q", f, got)
		}
	}

	short := []UsedSecret{{Name: "s", Rendered: "p@ss w", Placeholder: "{{s}}"}}
	for _, f := range []string{"p@ss w", "p%40ss+w", "p@ss%20w"} {
		if got := Replacer(short).Replace(f); got != "{{s}}" {
			t.Errorf("short secret spelling %q masked as %q", f, got)
		}
	}
	if got := Replacer(short).Replace("cEBzcyB3"); got != "cEBzcyB3" {
		t.Errorf("short secret base64 masked as %q, want untouched", got)
	}

	shadow := []UsedSecret{
		{Name: "x", Rendered: "abcdefgh", Placeholder: "{{x}}"},
		{Name: "y", Rendered: "YWJjZGVmZ2", Placeholder: "{{y}}"},
	}
	if got := Replacer(shadow).Replace("YWJjZGVmZ2g="); got != "{{x}}" {
		t.Errorf("base64 of x masked as %q, want {{x}}", got)
	}

	if ReplacerPairs(nil) != nil || ReplacerPairs([]UsedSecret{{Rendered: ""}}) != nil {
		t.Error("no usable secret must yield nil pairs")
	}
}
