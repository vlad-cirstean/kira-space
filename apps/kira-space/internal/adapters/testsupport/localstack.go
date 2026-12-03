package testsupport

import (
	"context"
	"fmt"
	"net/http"
	"net/http/httptest"
	"net/http/httputil"
	"net/url"
	"sync"
	"time"

	"github.com/testcontainers/testcontainers-go"
	"github.com/testcontainers/testcontainers-go/wait"
)

// LocalStackImage is already namespaced (no library/ prefix), per CLAUDE.md's Docker section.
const (
	LocalStackImage           = "localstack/localstack:4.14.0"
	localStackPort            = "4566/tcp"
	localStackStartupTimeout  = 120 * time.Second
	LocalStackStaticAccessKey = "test"
	LocalStackStaticSecret    = "test"
	LocalStackRegion          = "us-east-1"
)

// startLocalStack is a bare GenericContainer, never testcontainers-go/modules/localstack: that module bind-mounts the
// Docker socket behind a panicking Must* and pulls in aws-sdk-go v1 alongside v2.
func startLocalStack(ctx context.Context, services string) (testcontainers.Container, string, error) {
	req := testcontainers.ContainerRequest{
		Image:        ImageFor("localstack", LocalStackImage),
		ExposedPorts: []string{localStackPort},
		Env:          map[string]string{"SERVICES": services},
		WaitingFor:   wait.ForHTTP("/_localstack/health").WithPort(localStackPort).WithStartupTimeout(localStackStartupTimeout),
	}
	c, err := testcontainers.GenericContainer(ctx, testcontainers.GenericContainerRequest{
		ContainerRequest: req,
		Started:          true,
	})
	if err != nil {
		return nil, "", err
	}
	host, err := c.Host(ctx)
	if err != nil {
		return c, "", err
	}
	port, err := c.MappedPort(ctx, localStackPort)
	if err != nil {
		return c, "", err
	}
	return c, fmt.Sprintf("http://%s:%s", host, port.Port()), nil
}

// OperationCountingProxy is a reverse proxy in front of LocalStack counting requests by exact X-Amz-Target. Go cannot spy
// on an adapter's SDK client, and a production test hook is worse; options.endpoint is the one injection point.
type OperationCountingProxy struct {
	Endpoint string // hand this to a fixture's options.endpoint in place of the container's own

	server *httptest.Server
	target string
	mu     sync.Mutex
	count  int
}

// NewOperationCountingProxy starts a proxy in front of backendEndpoint counting requests whose X-Amz-Target equals target.
func NewOperationCountingProxy(backendEndpoint, target string) (*OperationCountingProxy, error) {
	backend, err := url.Parse(backendEndpoint)
	if err != nil {
		return nil, err
	}
	p := &OperationCountingProxy{target: target}
	proxy := httputil.NewSingleHostReverseProxy(backend)
	origDirector := proxy.Director
	proxy.Director = func(r *http.Request) {
		origDirector(r)
		if r.Header.Get("X-Amz-Target") == p.target {
			p.mu.Lock()
			p.count++
			p.mu.Unlock()
		}
	}
	p.server = httptest.NewServer(proxy)
	p.Endpoint = p.server.URL
	return p, nil
}

// Count returns the number of matching requests seen so far.
func (p *OperationCountingProxy) Count() int {
	p.mu.Lock()
	defer p.mu.Unlock()
	return p.count
}

// Reset zeroes the counter.
func (p *OperationCountingProxy) Reset() {
	p.mu.Lock()
	p.count = 0
	p.mu.Unlock()
}

// Close shuts the proxy down; call it from the owning fixture's stop function.
func (p *OperationCountingProxy) Close() { p.server.Close() }
