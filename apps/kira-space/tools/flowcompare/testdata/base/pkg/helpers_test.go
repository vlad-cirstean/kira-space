package pkg_test

import "testing"

func mustBeUp(t *testing.T, app any) {
	if app == nil {
		t.Fatal("app is down")
	}
}
