package dockerflow

import (
	"io"
	"net"
	"net/http"
	"net/http/httputil"
	"net/url"
	"strings"
	"sync/atomic"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/docker"
)

// outward is this machine's own address that is not loopback, which no proxy setting exempts.
func outward(t *testing.T) string {
	t.Helper()
	addrs, err := net.InterfaceAddrs()
	if err != nil {
		t.Fatal(err)
	}
	for _, a := range addrs {
		if ip, ok := a.(*net.IPNet); ok && ip.IP.To4() != nil && !ip.IP.IsLoopback() && !ip.IP.IsLinkLocalUnicast() {
			return ip.IP.String()
		}
	}
	t.Fatal("no address but loopback")
	return ""
}

// engineOnTCP serves the engine's socket on ip.
func engineOnTCP(t *testing.T, ip, socket string) string {
	t.Helper()
	l, err := net.Listen("tcp", ip+":0")
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = l.Close() })
	go func() {
		for {
			in, err := l.Accept()
			if err != nil {
				return
			}
			out, err := net.Dial("unix", socket)
			if err != nil {
				_ = in.Close()
				continue
			}
			go func() { _, _ = io.Copy(out, in); _ = out.Close() }()
			go func() { _, _ = io.Copy(in, out); _ = in.Close() }()
		}
	}()
	return l.Addr().String()
}

// forwardProxy counts the requests for engine that reach it in absolute form.
func forwardProxy(t *testing.T, engine string) (string, *atomic.Int64) {
	t.Helper()
	var seen atomic.Int64
	forward := &httputil.ReverseProxy{Rewrite: func(r *httputil.ProxyRequest) {
		r.SetURL(&url.URL{Scheme: "http", Host: engine})
	}, FlushInterval: -1}
	l, err := net.Listen("tcp", "127.0.0.1:0")
	if err != nil {
		t.Fatal(err)
	}
	srv := &http.Server{Handler: http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.URL.Host == engine {
			seen.Add(1)
		}
		forward.ServeHTTP(w, r)
	})}
	t.Cleanup(func() { _ = srv.Close() })
	go func() { _ = srv.Serve(l) }()
	return "http://" + l.Addr().String(), &seen
}

func TestProxyToEngine(t *testing.T) {
	d := rig.RequireDocker(t)
	socket, ok := strings.CutPrefix(d.Host, "unix://")
	if !ok {
		t.Fatalf("engine %q has no socket to serve on TCP", d.Host)
	}
	ip := outward(t)
	engine := engineOnTCP(t, ip, socket)
	proxy, seen := forwardProxy(t, engine)
	id := sleeper(d, "proxied", nil)

	list := func(noProxy string) {
		t.Helper()
		app := wireapp.New(t,
			wireapp.WithEnv("DOCKER_HOST", "tcp://"+engine),
			wireapp.WithEnv("HTTP_PROXY", proxy), wireapp.WithEnv("http_proxy", proxy),
			wireapp.WithEnv("NO_PROXY", noProxy), wireapp.WithEnv("no_proxy", noProxy))
		all, err := app.W.Docker.Containers(docker.ListArgs{All: true})
		if err != nil {
			t.Fatal(err)
		}
		if findContainer(all, id) == nil {
			t.Fatalf("container %s not listed over %s", id, engine)
		}
	}
	list("")
	if seen.Load() == 0 {
		t.Fatal("the proxy saw no request")
	}
	before := seen.Load()
	list(ip)
	if now := seen.Load(); now != before {
		t.Fatalf("NO_PROXY=%s: the proxy saw %d more requests", ip, now-before)
	}
}
