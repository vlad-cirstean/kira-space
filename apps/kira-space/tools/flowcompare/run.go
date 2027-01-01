package main

import (
	"bufio"
	"bytes"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"os"
	"path"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/tools/internal/toolout"
	"github.com/kirathecat/kira-studio/internal/toolexec"
)

// testEvent is the part of `go test -json` output the checks read.
type testEvent struct{ Action, Package, Test, Output string }

// testTimeout is per package: the largest one must fit, and go test's own ten minutes would cut it.
const testTimeout = "30m"

const (
	passed  = "pass"
	failed  = "fail"
	skipped = "skip"
)

// testRun is what a run of the tests of some packages showed.
type testRun struct {
	ran     map[string]bool   // packages with at least one test
	results map[string]string // "package.Test" to passed, failed or skipped
	broken  map[string]bool   // packages that failed
}

func readEvents(r io.Reader, log io.Writer) (testRun, error) {
	run := testRun{ran: map[string]bool{}, results: map[string]string{}, broken: map[string]bool{}}
	lines := bufio.NewScanner(r)
	lines.Buffer(make([]byte, 0, 64*1024), 16<<20)
	for lines.Scan() {
		var e testEvent
		if json.Unmarshal(lines.Bytes(), &e) != nil {
			fmt.Fprintln(log, lines.Text()) // build output is no event
			continue
		}
		if e.Action == "build-output" {
			fmt.Fprint(log, e.Output)
		}
		pkg := path.Base(e.Package)
		if e.Test == "" {
			if e.Action == failed {
				run.broken[pkg] = true
			}
			continue
		}
		if strings.Contains(e.Test, "/") {
			continue
		}
		run.ran[pkg] = true
		switch e.Action {
		case passed, failed, skipped:
			run.results[pkg+"."+e.Test] = e.Action
		}
	}
	return run, lines.Err()
}

// runTests runs the tests of the packages against a backend. A package in which no test ran is an
// error, as nothing was checked.
func runTests(root, backend string, packages, flags []string, log io.Writer) (testRun, error) {
	wanted, err := toolout.Read(root, nil, "go", append([]string{"list"}, packages...)...)
	if err != nil {
		return testRun{}, err
	}
	// -p 1: two backends at once would want the same port.
	args := append([]string{"test", "-json", "-count=1", "-p", "1", "-timeout", testTimeout}, flags...)
	out, err := toolout.Read(root, append(os.Environ(), "KIRA_TEST_BACKEND="+backend), "go",
		append(args, packages...)...)
	// Tests are meant to fail here, so a non-zero exit is a normal end.
	var exit *toolexec.ExecError
	if err != nil && !errors.As(err, &exit) {
		return testRun{}, err
	}
	run, err := readEvents(bytes.NewReader(out), log)
	if err != nil {
		return run, err
	}
	for _, p := range strings.Fields(string(wanted)) {
		if !run.ran[path.Base(p)] {
			return run, fmt.Errorf("%s: no test ran, so nothing was checked", p)
		}
	}
	return run, nil
}
