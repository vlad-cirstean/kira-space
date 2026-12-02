package execcmd

import (
	"encoding/json"
	"strings"
	"testing"
)

func TestRedactSecrets(t *testing.T) {
	single := `{"apiVersion":"v1","kind":"Secret","metadata":{"name":"db","annotations":{"kubectl.kubernetes.io/last-applied-configuration":"{\"data\":{\"pw\":\"cHc=\"}}","keep":"visible"}},"data":{"pw":"cHc="},"stringData":{"raw":"hunter2"},"type":"Opaque"}`
	list := `{"kind":"List","items":[{"kind":"Secret","metadata":{"name":"a"},"data":{"k":"dmFs"}},{"metadata":{"name":"b"},"data":{"k2":"dmFsMg=="}}]}`
	mixed := `{"kind":"List","items":[{"kind":"Pod","metadata":{"name":"p"},"spec":{"x":"y"}},{"kind":"Secret","data":{"k":"dmFs"}}]}`
	for _, c := range []struct {
		name, in string
		leaks    []string
		keeps    []string
	}{
		{"single", single, []string{"cHc=", "hunter2"}, []string{`"pw"`, `"raw"`, `"keep": "visible"`, "Opaque"}},
		{"list", list, []string{"dmFs", "dmFsMg"}, []string{`"k"`, `"k2"`}},
		{"mixed", mixed, []string{"dmFs"}, []string{`"x": "y"`}},
	} {
		out, err := RedactSecrets(c.in)
		if err != nil {
			t.Fatalf("%s: %v", c.name, err)
		}
		for _, l := range c.leaks {
			if strings.Contains(out, l) {
				t.Errorf("%s: output still holds %q: %s", c.name, l, out)
			}
		}
		for _, k := range c.keeps {
			if !strings.Contains(out, k) {
				t.Errorf("%s: output lost %q: %s", c.name, k, out)
			}
		}
		if !json.Valid([]byte(out)) {
			t.Errorf("%s: output is not JSON", c.name)
		}
	}
	for _, bad := range []string{"NAME TYPE\ndb Opaque\n", `{"a":1} {"b":2}`, ""} {
		if _, err := RedactSecrets(bad); err == nil {
			t.Errorf("%q: want a withheld error", bad)
		}
	}
}

func TestSecretOutput(t *testing.T) {
	cases := []struct {
		in    string
		force bool
		want  string
		json  bool
	}{
		{"kubectl get secret db --context c", false, "kubectl get secret db --context c", false},
		{"kubectl get secret db --context c", true, "kubectl get secret db --context c --output=json", true},
		{"kubectl get secret db --context c -o yaml", false, "kubectl get secret db --context c -o yaml --output=json", true},
		{"kubectl get secret db --context c --output=yaml", false, "kubectl get secret db --context c --output=yaml --output=json", true},
		{"kubectl get secret db --context c -oyaml", false, "kubectl get secret db --context c -oyaml --output=json", true},
		{"kubectl get secrets --context c -Aoyaml", false, "kubectl get secrets --context c -Aoyaml --output=json", true},
		{"kubectl get secrets --context c -Ao yaml", false, "kubectl get secrets --context c -Ao yaml --output=json", true},
		{"kubectl get secret db --context c -o json", false, "kubectl get secret db --context c -o json", true},
		{"kubectl get secret --context c -o name", true, "kubectl get secret --context c -o name", false},
	}
	for _, c := range cases {
		got, isJSON := SecretOutput(strings.Fields(c.in), c.force)
		if strings.Join(got, " ") != c.want || isJSON != c.json {
			t.Errorf("%q force=%v: got %q json=%v, want %q json=%v", c.in, c.force, strings.Join(got, " "), isJSON, c.want, c.json)
		}
	}
}
