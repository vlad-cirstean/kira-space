package main

import (
	"bufio"
	"bytes"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"os"
	"os/exec"
	"path"
	"strings"
)

// testEvent is the part of `go test -json` output the check reads.
type testEvent struct{ Action, Package, Test, Output string }

// emptyRun is what a run of the tests against the empty backend showed.
type emptyRun struct {
	ran    map[string]bool // packages with at least one test
	passed map[string]bool // "package.Test"
}

func readEvents(r io.Reader, log io.Writer) (emptyRun, error) {
	run := emptyRun{ran: map[string]bool{}, passed: map[string]bool{}}
	lines := bufio.NewScanner(r)
	lines.Buffer(make([]byte, 0, 64*1024), 16<<20)
	for lines.Scan() {
		var e testEvent
		if json.Unmarshal(lines.Bytes(), &e) != nil {
			fmt.Fprintln(log, lines.Text()) // build output is no event
			continue
		}
		if e.Test == "" || strings.Contains(e.Test, "/") {
			continue
		}
		pkg := path.Base(e.Package)
		run.ran[pkg] = true
		if e.Action == "pass" {
			run.passed[pkg+"."+e.Test] = true
		}
	}
	return run, lines.Err()
}

// check compares the passes with the listed ones, for the packages that ran.
func (r emptyRun) check(exempt map[string]string) findings {
	out := findings{}
	for key := range r.passed {
		if exempt[key] == "" {
			out.add(key, "passes against the empty backend")
		}
	}
	for key := range exempt {
		pkg, _, _ := strings.Cut(key, ".")
		if r.ran[pkg] && !r.passed[key] {
			out.add(key, "listed as passing against the empty backend, but does not pass")
		}
	}
	return out
}

// runEmpty runs the tests of the packages with the empty backend.
func runEmpty(root string, packages []string, log io.Writer) (emptyRun, error) {
	list := exec.Command("go", append([]string{"list"}, packages...)...)
	list.Stderr = os.Stderr
	wanted, err := list.Output()
	if err != nil {
		return emptyRun{}, fmt.Errorf("go list: %w", err)
	}
	// -p 1: two backends at once would want the same port.
	cmd := exec.Command("go", append([]string{"test", "-json", "-count=1", "-p", "1"}, packages...)...)
	cmd.Env = append(os.Environ(), "KIRA_TEST_BACKEND=empty")
	var out bytes.Buffer
	cmd.Stdout, cmd.Stderr = &out, os.Stderr
	// Tests are meant to fail here, so a non-zero exit is the normal end.
	var exit *exec.ExitError
	if err := cmd.Run(); err != nil && !errors.As(err, &exit) {
		return emptyRun{}, fmt.Errorf("go test: %w", err)
	}
	run, err := readEvents(&out, log)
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
