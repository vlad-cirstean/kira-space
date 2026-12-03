// Package testsupport is the real-container fixture layer: the Docker gate, container startup and seed-SQL loading, one
// container per test binary, started lazily and reused.
package testsupport

import (
	"context"
	"os"
	"os/exec"
	"path/filepath"
	"runtime"
	"sync"
	"testing"
	"time"

	"github.com/testcontainers/testcontainers-go"
	tcpostgres "github.com/testcontainers/testcontainers-go/modules/postgres"
	"github.com/testcontainers/testcontainers-go/wait"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// DockerUnavailableMessage points at this environment's startup procedure (CLAUDE.md's Docker section).
const DockerUnavailableMessage = "Docker daemon unreachable — see CLAUDE.md's Docker section for " +
	"how to start it (nohup dockerd, or colima start on macOS) and retry."

const dockerProbeTimeout = 5 * time.Second

var (
	dockerProbeOnce   sync.Once
	dockerProbeResult bool
)

// IsDockerAvailable reports whether the Docker daemon answers.
func IsDockerAvailable() bool {
	dockerProbeOnce.Do(func() {
		ctx, cancel := context.WithTimeout(context.Background(), dockerProbeTimeout)
		defer cancel()
		dockerProbeResult = exec.CommandContext(ctx, "docker", "info").Run() == nil
	})
	return dockerProbeResult
}

// PgFixture is the memoized Postgres container fixture.
type PgFixture struct {
	URI       string
	Config    model.ResolvedConnectionConfig
	container testcontainers.Container
}

// ConnectionID satisfies hasConnectionID.
func (f PgFixture) ConnectionID() string { return f.Config.ID }

var pgMemo fixture[PgFixture]

// repoRoot resolves the repository root relative to this source file, so the seed SQL path does
// not depend on the test binary's own working directory.
func repoRoot() string {
	_, thisFile, _, _ := runtime.Caller(0)
	return filepath.Join(filepath.Dir(thisFile), "..", "..", "..", "..", "..")
}

const (
	defaultPostgresImage = "postgres:17.11-alpine"
	password             = FixturePassword
	database             = "kira_test"
)

// StartPostgres starts or reuses the Postgres fixture. It skips the test, never a silent pass or a hard failure, when the
// daemon is unreachable.
func StartPostgres(t *testing.T) *PgFixture {
	return pgMemo.start(t, "postgres container", startPostgres)
}

// StopPostgres terminates the memoized container; call once from TestMain after m.Run().
func StopPostgres() {
	pgMemo.stop(func(f *PgFixture) { _ = f.container.Terminate(context.Background()) })
}

func startPostgres() (*PgFixture, error) {
	ctx := context.Background()

	// Postgres logs "database system is ready to accept connections" twice (initdb double-boot); wait for
	// the second, since testcontainers-go has no built-in pg_isready healthcheck.
	container, err := tcpostgres.Run(ctx, ImageFor("postgres", defaultPostgresImage),
		tcpostgres.WithDatabase(database),
		tcpostgres.WithUsername("postgres"),
		tcpostgres.WithPassword(password),
		testcontainers.WithWaitStrategy(
			wait.ForLog("database system is ready to accept connections").WithOccurrence(2).WithStartupTimeout(120*time.Second),
		),
	)
	if err != nil {
		return nil, err
	}

	host, err := container.Host(ctx)
	if err != nil {
		return nil, err
	}
	port, err := container.MappedPort(ctx, "5432/tcp")
	if err != nil {
		return nil, err
	}
	uri := "postgres://postgres:" + password + "@" + host + ":" + port.Port() + "/" + database

	seedPath := filepath.Join(repoRoot(), "packages", "db-fixtures", "fixtures", "0001_seed.sql")
	seedSQL, err := os.ReadFile(seedPath)
	if err != nil {
		return nil, err
	}
	if err := seedDatabase(ctx, uri, string(seedSQL)); err != nil {
		return nil, err
	}
	// app.big_rows is created by the seed file but populated and ANALYZEd separately, unconditionally here since every test
	// wants the 1,000,000-row table.
	if err := seedBigRows(ctx, uri); err != nil {
		return nil, err
	}

	now := time.Now().UTC().Format(time.RFC3339Nano)
	hostCopy, portInt := host, int(port.Num())
	cfg := model.ResolvedConnectionConfig{
		ID: "test-postgres", SortOrder: 0, CreatedAt: now, UpdatedAt: now,
		Name: "Test Postgres", Kind: "postgres", Color: "blue", Mode: "fields", ReadOnly: false,
		Host: &hostCopy, Port: &portInt, Database: Strp(database), Username: Strp("postgres"),
		Options: map[string]any{}, Password: Strp(password),
	}
	return &PgFixture{URI: uri, Config: cfg, container: container}, nil
}
