package pkg_test

import (
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/internal/testx"
)

const grace = 2 * time.Second

func TestKept(t *testing.T) {
	app := newApp(t)
	app.Contract(t, "scen", "Service.Method", 1)
	testx.WaitUntil(t, grace, func() bool { return true })
	mustBeUp(t, app)
	mustBeUp(t, app)
}

func TestGone(t *testing.T) { t.Fatal("never converted") }

func TestMessage(t *testing.T) {
	check(t, 1)
}

func TestContract(t *testing.T) {
	app := newApp(t)
	app.Contract(t, "scen", "Service.Other", 2)
}

func TestSubtest(t *testing.T) {
	t.Run("first", func(t *testing.T) {})
	t.Run("second", func(t *testing.T) {})
}

func TestUnnamed(t *testing.T) {
	err := do()
	if err != nil {
		t.Fatal(err)
	}
}

func TestHelperCall(t *testing.T) {
	app := newApp(t)
	mustBeUp(t, app)
	mustBeUp(t, app)
}

func TestSkip(t *testing.T) {}

func TestCompleteFlowtest(t *testing.T) {}

func TestCompleteHarness(t *testing.T) {}

func TestCompleteWire(t *testing.T) {}

func TestWait(t *testing.T) {
	app := newApp(t)
	waitRow(t, app, 5*time.Second)
}

func check(t *testing.T, n int) {
	if n != 1 {
		t.Errorf("n = %d, want one", n)
	}
}
