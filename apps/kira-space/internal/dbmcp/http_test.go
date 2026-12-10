package dbmcp

import (
	"context"
	"fmt"
	"net"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
	"time"
)

func TestBindHTTPRefusesFallbackOnPortConflict(t *testing.T) {
	// Occupy an OS-chosen port and aim bindHTTP at it: no fixed port, so nothing else can hold it.
	occupied, err := net.Listen("tcp", "127.0.0.1:0")
	if err != nil {
		t.Fatalf("listen: %v", err)
	}
	t.Cleanup(func() { _ = occupied.Close() })
	port := occupied.Addr().(*net.TCPAddr).Port

	s := &Server{cfg: Config{Port: port}}
	err = s.bindHTTP()
	if err == nil {
		t.Fatalf("bindHTTP succeeded despite port %d being taken — want a refusal, not a fallback bind", port)
	}
	if !strings.Contains(err.Error(), fmt.Sprintf("%d", port)) {
		t.Fatalf("error = %q, want it to name the conflicting port", err.Error())
	}
	if s.httpSrv != nil {
		t.Fatal("s.httpSrv was set despite bindHTTP returning an error — no fallback listener must be left behind")
	}
}

// go-sdk detaches the tool handler's context from the HTTP request, so a client that goes away must
// still cancel it.
func TestRequestCancellationReachesDetachedHandlerContext(t *testing.T) {
	handlerCtx := make(chan context.Context, 1)
	h := withRequestContext(http.HandlerFunc(func(_ http.ResponseWriter, r *http.Request) {
		detached := context.WithoutCancel(r.Context())
		ctx, cancel := bindRequestCancellation(detached)
		defer cancel()
		handlerCtx <- ctx
		<-ctx.Done()
	}))

	reqCtx, cancelReq := context.WithCancel(context.Background())
	done := make(chan struct{})
	go func() {
		h.ServeHTTP(httptest.NewRecorder(), httptest.NewRequest(http.MethodPost, "/mcp", nil).WithContext(reqCtx))
		close(done)
	}()
	ctx := <-handlerCtx
	if ctx.Err() != nil {
		t.Fatal("handler context cancelled before the request ended")
	}
	cancelReq()
	select {
	case <-done:
	case <-time.After(2 * time.Second):
		t.Fatal("handler context not cancelled after the request context ended")
	}
}
