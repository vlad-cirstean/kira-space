package adeflow_test

import (
	"strings"
	"testing"
)

func mustLack(t *testing.T, what, got string, nots ...string) {
	t.Helper()
	for _, n := range nots {
		if strings.Contains(got, n) {
			t.Fatalf("%s has %q:\n%s", what, n, got)
		}
	}
}
