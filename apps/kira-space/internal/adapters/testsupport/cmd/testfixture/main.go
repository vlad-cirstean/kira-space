// Command testfixture runs one seeded database container until its stdin closes (testfixture
// <postgres|mariadb|kafka>). It prints the connection as one JSON line once ready.
package main

import (
	"encoding/json"
	"fmt"
	"io"
	"os"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters/testsupport"
)

func main() {
	if len(os.Args) != 2 {
		fail(fmt.Errorf("usage: testfixture <postgres|mariadb|kafka>"))
	}
	cfg, stop, err := testsupport.Serve(os.Args[1])
	if err != nil {
		fail(err)
	}
	defer stop()
	if err := json.NewEncoder(os.Stdout).Encode(cfg); err != nil {
		fail(err)
	}
	_, _ = io.Copy(io.Discard, os.Stdin)
}

func fail(err error) {
	fmt.Fprintln(os.Stderr, "testfixture:", err)
	os.Exit(1)
}
