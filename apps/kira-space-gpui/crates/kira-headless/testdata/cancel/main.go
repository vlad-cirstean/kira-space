// Command cancel drives kira-headless with the Go protocol client, which waits for the answer of
// every call it cancels. Usage: cancel <kira-headless> <wire schema>.
package main

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"os"
	"os/exec"
	"time"

	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/sidecar/client"
)

const limit = 20 * time.Second

func main() {
	if err := run(os.Args[1], os.Args[2]); err != nil {
		fmt.Fprintln(os.Stderr, err)
		os.Exit(1)
	}
}

func run(program, schema string) error {
	// A call the backend never answers waits for ever.
	time.AfterFunc(3*limit, func() {
		fmt.Fprintln(os.Stderr, "the backend left a call unanswered")
		os.Exit(1)
	})
	cmd := exec.Command(program)
	cmd.Stderr = os.Stderr
	in, err := cmd.StdoutPipe()
	if err != nil {
		return err
	}
	out, err := cmd.StdinPipe()
	if err != nil {
		return err
	}
	if err := cmd.Start(); err != nil {
		return err
	}
	defer func() { _ = cmd.Process.Kill(); _ = cmd.Wait() }()

	held, gaveUp := make(chan struct{}, 1), make(chan struct{}, 1)
	conn, err := client.Dial(in, out, client.Options{
		Schema: schema,
		Host: func(ctx context.Context, method string, args json.RawMessage) (any, error) {
			switch method {
			case "test.echo":
				return args, nil
			case "test.hold", "clipboard.text":
				held <- struct{}{}
				<-ctx.Done()
				gaveUp <- struct{}{}
				return nil, ctx.Err()
			}
			return nil, fmt.Errorf("unexpected host call %s", method)
		},
	})
	if err != nil {
		return err
	}
	defer conn.Close()

	ctx, cancel := context.WithTimeout(context.Background(), 300*time.Millisecond)
	defer cancel()
	if err := cancelled(conn.Call(ctx, "RustTest.Hold", nil, nil)); err != nil {
		return err
	}

	// By name, and through a service's context.
	for _, c := range []struct {
		method string
		args   []any
	}{{"RustTest.TestCall", []any{"test.hold", nil}}, {"RustTest.HostEcho", nil}} {
		ctx, cancel := context.WithCancel(context.Background())
		defer cancel()
		go func() {
			<-held
			cancel()
		}()
		if err := cancelled(conn.Call(ctx, c.method, c.args, nil)); err != nil {
			return err
		}
		select {
		case <-gaveUp:
		case <-time.After(limit):
			return fmt.Errorf("%s: the backend kept its host call", c.method)
		}
	}

	var echoed map[string]int
	args := []any{"test.echo", map[string]int{"a": 1}}
	if err := conn.Call(context.Background(), "RustTest.TestCall", args, &echoed); err != nil {
		return err
	}
	if echoed["a"] != 1 {
		return fmt.Errorf("test.echo answered %v", echoed)
	}
	return conn.Err()
}

func cancelled(err error) error {
	var answer *ipcerr.Error
	if !errors.As(err, &answer) || answer.Code != string(ipcerr.CodeCancelled) {
		return fmt.Errorf("a cancelled call answered %v", err)
	}
	return nil
}
