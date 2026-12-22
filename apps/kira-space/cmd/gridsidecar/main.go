// gridsidecar serves pages of one SQLite file over loopback HTTP or, with -stdio, over framed
// stdin and stdout, through the app's own read path
// (adapterhost.Dispatcher). It exists to feed an external grid experiment real pages; nothing in
// the app starts it.
package main

import (
	"context"
	"encoding/json"
	"errors"
	"flag"
	"fmt"
	"log"
	"net"
	"net/http"
	"os"
	"os/signal"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapterhost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	_ "github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters/sqlite"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/enginecache"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/ids"
)

const (
	cacheBudgetBytes = 64 << 20
	maxBodyBytes     = 64 << 10
	connectionID     = "gridsidecar"
	dbPath           = "database:main"
)

// The recursive INSERT keeps the seed in one statement: row i gets a NULL note each 7th row and a
// two-line note each 11th.
var seedStatements = []string{
	`CREATE TABLE rows (
		id INTEGER PRIMARY KEY,
		label TEXT NOT NULL,
		note TEXT,
		amount REAL,
		created_at TEXT NOT NULL
	)`,
	`WITH RECURSIVE seq(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM seq WHERE i < %d)
	INSERT INTO rows
	SELECT i, 'row ' || i,
		CASE WHEN i %% 7 = 0 THEN NULL
			WHEN i %% 11 = 0 THEN 'first line ' || i || char(10) || 'second line'
			ELSE 'note ' || i END,
		i * 1.25,
		strftime('%%Y-%%m-%%d %%H:%%M:%%S', 1700000000 + i * 37, 'unixepoch')
	FROM seq`,
}

type app struct {
	dispatcher *adapterhost.Dispatcher
}

func main() {
	dbFile := flag.String("db", "", "existing SQLite file")
	addr := flag.String("addr", "127.0.0.1:7071", "loopback listen address")
	seed := flag.Int("seed", 0, "create table rows with this many rows, then exit")
	stdio := flag.Bool("stdio", false, "serve framed requests on stdin and stdout instead of HTTP")
	flag.Parse()
	if *dbFile == "" {
		log.Fatal("gridsidecar: -db is required")
	}
	if err := run(*dbFile, *addr, *seed, *stdio); err != nil {
		log.Fatalf("gridsidecar: %v", err)
	}
}

func run(dbFile, addr string, seed int, stdio bool) error {
	var listener net.Listener
	if seed == 0 && !stdio {
		var err error
		if listener, err = listenLoopback(addr); err != nil {
			return err
		}
		defer listener.Close()
	}

	deps := adapters.Deps{Log: func(level, message string) {}}
	cache := enginecache.NewCache(cacheBudgetBytes, deps.Log)
	router := adapterhost.NewRouter(deps, cache)
	dispatcher := adapterhost.NewDispatcher(router.Host(), cache)

	ctx, stop := signal.NotifyContext(context.Background(), os.Interrupt)
	defer stop()
	file := dbFile
	if _, err := router.Connect(ctx, model.ResolvedConnectionConfig{
		ID: connectionID, Name: "grid", Kind: "sqlite", Mode: "fields", ReadOnly: seed == 0, Database: &file,
	}); err != nil {
		return fmt.Errorf("connect: %w", err)
	}
	defer func() { _ = router.Disconnect(context.Background(), connectionID) }()

	if seed > 0 {
		return seedRows(ctx, dispatcher, seed)
	}

	a := &app{dispatcher: dispatcher}
	if stdio {
		return serveStdio(ctx, a, os.Stdin, os.Stdout)
	}
	mux := http.NewServeMux()
	mux.HandleFunc("POST /read", a.read)
	mux.HandleFunc("POST /count", a.count)
	srv := &http.Server{
		Handler:           http.NewCrossOriginProtection().Handler(hostGuard(listener.Addr().String(), mux)),
		ReadHeaderTimeout: 10 * time.Second,
	}
	go func() {
		<-ctx.Done()
		shutdownCtx, cancel := context.WithTimeout(context.Background(), 5*time.Second)
		defer cancel()
		_ = srv.Shutdown(shutdownCtx)
	}()
	log.Printf("gridsidecar: serving %s on http://%s", dbFile, listener.Addr())
	if err := srv.Serve(listener); !errors.Is(err, http.ErrServerClosed) {
		return err
	}
	return nil
}

func listenLoopback(addr string) (net.Listener, error) {
	host, _, err := net.SplitHostPort(addr)
	if err != nil {
		return nil, err
	}
	ip := net.ParseIP(host)
	if ip == nil || !ip.IsLoopback() {
		return nil, fmt.Errorf("-addr %q is not a loopback address", addr)
	}
	return net.Listen("tcp", addr)
}

// hostGuard refuses requests whose Host header differs from the bound address, which blocks DNS
// rebinding from a browser.
func hostGuard(bound string, next http.Handler) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.Host != bound {
			writeError(w, http.StatusForbidden, errors.New("host not allowed"))
			return
		}
		next.ServeHTTP(w, r)
	})
}

func seedRows(ctx context.Context, d *adapterhost.Dispatcher, rows int) error {
	stmts := []string{seedStatements[0], fmt.Sprintf(seedStatements[1], rows)}
	start := time.Now()
	_, err := d.Execute(ctx, adapterhost.ExecuteRequestWire{
		OpID: ids.NewID(), ConnectionID: connectionID, Path: dbPath, Statements: stmts,
	})
	if err != nil {
		return fmt.Errorf("seed: %w", err)
	}
	log.Printf("gridsidecar: seeded %d rows in %s", rows, time.Since(start).Round(time.Millisecond))
	return nil
}

func (a *app) read(w http.ResponseWriter, r *http.Request) {
	var req adapterhost.ReadRequestWire
	if !decode(w, r, &req) {
		return
	}
	req.OpID, req.ConnectionID = ids.NewID(), connectionID
	if err := req.Validate(); err != nil {
		writeError(w, http.StatusBadRequest, err)
		return
	}
	resp, err := a.dispatcher.Read(r.Context(), req)
	reply(w, resp, err)
}

func (a *app) count(w http.ResponseWriter, r *http.Request) {
	var req adapterhost.CountRequestWire
	if !decode(w, r, &req) {
		return
	}
	req.OpID, req.ConnectionID = ids.NewID(), connectionID
	if err := req.Validate(); err != nil {
		writeError(w, http.StatusBadRequest, err)
		return
	}
	resp, err := a.dispatcher.Count(r.Context(), req)
	reply(w, resp, err)
}

func decode(w http.ResponseWriter, r *http.Request, into any) bool {
	dec := json.NewDecoder(http.MaxBytesReader(w, r.Body, maxBodyBytes))
	dec.DisallowUnknownFields()
	if err := dec.Decode(into); err != nil {
		writeError(w, http.StatusBadRequest, err)
		return false
	}
	return true
}

func reply(w http.ResponseWriter, body any, err error) {
	if err != nil {
		writeError(w, http.StatusBadGateway, err)
		return
	}
	w.Header().Set("Content-Type", "application/json")
	_ = json.NewEncoder(w).Encode(body)
}

func writeError(w http.ResponseWriter, status int, err error) {
	w.Header().Set("Content-Type", "application/json")
	w.WriteHeader(status)
	_ = json.NewEncoder(w).Encode(map[string]string{"error": err.Error()})
}
