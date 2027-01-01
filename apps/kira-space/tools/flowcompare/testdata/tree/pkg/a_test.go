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

func TestMessage(t *testing.T) {
	check(t, 1)
}

func TestContract(t *testing.T) {
	app := newApp(t)
	_ = app
}

func TestSubtest(t *testing.T) {
	t.Run("first", func(t *testing.T) {})
}

func TestUnnamed(t *testing.T) {
	err := do()
	if err != nil {
		return
	}
}

func TestHelperCall(t *testing.T) {
	app := newApp(t)
	mustBeUp(t, app)
}

func TestSkip(t *testing.T) { t.Skip("later") }

func TestCompleteFlowtest(t *testing.T) { flowtest.Complete(t) }

func TestCompleteHarness(t *testing.T) { flowharness.Complete(t) }

func TestCompleteWire(t *testing.T) { wireapp.Complete(t) }

func TestWait(t *testing.T) {
	app := newApp(t)
	waitRow(t, app, 30*time.Second)
}

func check(t *testing.T, n int) {
	if n != 1 {
		t.Errorf("wrong count %d", n)
	}
}
