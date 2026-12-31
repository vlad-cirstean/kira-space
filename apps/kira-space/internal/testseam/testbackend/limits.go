//go:build kiratest

package testbackend

import (
	"context"
	"strings"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapterhost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/dbmcp"
)

// The run_query limits no real engine trips deterministically. A marker in the statement stands
// for the measured figure.

func extraLimits(names []string) []dbmcp.Limit {
	all := map[string]dbmcp.Limit{"rows": rowsLimit{}, "time": timeLimit{}, "browse": browseLimit{}, "big": bigLimit{}}
	out := make([]dbmcp.Limit, 0, len(names))
	for _, n := range names {
		out = append(out, all[n])
	}
	return out
}

func overRows() *dbmcp.LimitHit {
	return &dbmcp.LimitHit{Limit: dbmcp.LimitExpensiveQuery, Measured: 5000, Max: 1000, Unit: dbmcp.UnitRows}
}

// rowsLimit stands for the EXPLAIN threshold.
type rowsLimit struct{}

func (rowsLimit) Name() string { return dbmcp.LimitExpensiveQuery }

func (rowsLimit) Check(_ context.Context, c dbmcp.LimitCall) (*dbmcp.LimitHit, error) {
	if !strings.Contains(c.SQL, "/* big */") {
		return nil, nil
	}
	return overRows(), nil
}

// bigLimit is rowsLimit that lets an exempt call through.
type bigLimit struct{}

func (bigLimit) Name() string { return dbmcp.LimitExpensiveQuery }

func (bigLimit) Check(_ context.Context, c dbmcp.LimitCall) (*dbmcp.LimitHit, error) {
	if c.Exempt || !strings.Contains(c.SQL, "/* big */") {
		return nil, nil
	}
	return overRows(), nil
}

// browseLimit stands for the row estimate of a masked preview filtering on 'big'.
type browseLimit struct{}

func (browseLimit) Name() string { return dbmcp.LimitExpensiveQuery }

func (browseLimit) Check(_ context.Context, c dbmcp.LimitCall) (*dbmcp.LimitHit, error) {
	if c.Mode != "masked" || !strings.Contains(c.SQL, "'big'") {
		return nil, nil
	}
	return overRows(), nil
}

// timeLimit stands for the statement timeout: a marked non-exempt statement is swapped for one the
// engine rejects.
type timeLimit struct{}

const timeoutTable = "kira_fake_timeout"

func (timeLimit) Name() string { return dbmcp.LimitStatementTimeout }

func (timeLimit) Apply(ctx context.Context, c dbmcp.LimitCall, req *adapterhost.ExecuteRequestWire) (context.Context, func()) {
	if !c.Exempt && strings.Contains(c.SQL, "/* slow */") {
		req.Statements = []string{"select * from " + timeoutTable}
	}
	return ctx, func() {}
}

func (timeLimit) Hit(_ dbmcp.LimitCall, err error, _ time.Duration) *dbmcp.LimitHit {
	if !strings.Contains(err.Error(), timeoutTable) {
		return nil
	}
	return &dbmcp.LimitHit{Limit: dbmcp.LimitStatementTimeout, Measured: 5200, Max: 5000, Unit: dbmcp.UnitMillis}
}
