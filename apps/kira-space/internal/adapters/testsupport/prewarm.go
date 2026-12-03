package testsupport

import "sync"

// prewarmers maps a fixture kind's name to a closure over its memo (fixture.go's fixture[T].get) and its
// start<Kind> function, one entry per kind; adding a fixture changes only what Prewarm can warm ahead.
var prewarmers = map[string]func() error{
	"postgres":   func() error { _, err := pgMemo.get(startPostgres); return err },
	"mariadb":    func() error { _, err := mariaMemo.get(startMariadb); return err },
	"mysql":      func() error { _, err := mysqlMemo.get(startMysql); return err },
	"clickhouse": func() error { _, err := clickhouseMemo.get(startClickHouse); return err },
	"redis":      func() error { _, err := redisMemo.get(startRedis); return err },
	"sqs":        func() error { _, err := sqsMemo.get(startSqs); return err },
	"s3":         func() error { _, err := s3Memo.get(startS3); return err },
	"mongo":      func() error { _, err := mongoMemo.get(startMongo); return err },
	"sqlite":     func() error { _, err := sqliteMemo.get(startSqlite); return err },
	"kafka":      func() error { _, err := kafkaMemo.get(startKafka); return err },
	"kafkasasl":  func() error { _, err := kafkaSaslMemo.get(startKafkaSasl); return err },
}

// Prewarm starts the named fixtures concurrently, so a package needing several containers pays the slowest
// startup, not the sum. Fixtures are memoized (fixture.go): later Start<Kind>(t) calls are cache hits, and
// a failed start surfaces through that Start's t.Fatalf. A no-op without Docker.
func Prewarm(kinds ...string) {
	if !IsDockerAvailable() {
		return
	}
	var wg sync.WaitGroup
	for _, kind := range kinds {
		start, ok := prewarmers[kind]
		if !ok {
			panic("testsupport: Prewarm: unknown fixture kind " + kind)
		}
		wg.Add(1)
		go func() {
			defer wg.Done()
			_ = start() // memoized: a failure here is remembered and reported by the later Start<Kind>(t)
		}()
	}
	wg.Wait()
}

// StopConcurrently tears down several memoized fixtures at once, for a TestMain that owns more
// than one.
func StopConcurrently(stops ...func()) {
	var wg sync.WaitGroup
	for _, stop := range stops {
		wg.Add(1)
		go func(stop func()) {
			defer wg.Done()
			stop()
		}(stop)
	}
	wg.Wait()
}
