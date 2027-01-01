package flowtest

import (
	"net/url"
	"strings"
)

var queryToComponent = strings.NewReplacer("+", "%20", "%21", "!", "%27", "'", "%28", "(", "%29", ")", "%2A", "*")

// NodePath encodes kind, name pairs as a tree path, names escaped as encodeURIComponent does.
func NodePath(kindName ...string) string {
	var parts []string
	for i := 0; i+1 < len(kindName); i += 2 {
		parts = append(parts, kindName[i]+":"+queryToComponent.Replace(url.QueryEscape(kindName[i+1])))
	}
	return strings.Join(parts, "/")
}
