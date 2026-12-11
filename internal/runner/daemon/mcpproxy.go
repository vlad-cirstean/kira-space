package daemon

import (
	"bufio"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"net"
	"net/http"
	"net/http/httputil"
	"net/url"
	"os"
	"path/filepath"
	"time"

	"github.com/google/renameio/v2"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
)

// MCPPortsFile keeps the proxy ports across daemon restarts; unlike state.json it outlives the
// daemon, so the next one binds the same ports and MCP configs written into the host stay valid.
const MCPPortsFile = "mcpports.json"

// mcpDialTimeout bounds the desktop's MCPReady answer.
const mcpDialTimeout = 10 * time.Second

// OfflineBody is the body of the 503 an MCP call gets while no desktop is linked.
const OfflineBody = `{"error":"Kira desktop offline"}`

type mcpPorts struct {
	Agent  int `json:"agent"`
	DB     int `json:"db"`
	Script int `json:"script,omitempty"` // absent in the file of an older daemon: a fresh port
}

// mcpProxy is three loopback listeners that forward each HTTP request to the desktop's matching MCP
// server over a stream the desktop link carries. No desktop means 503: tools fail closed.
type mcpProxy struct {
	s    *Server
	lns  map[string]net.Listener
	srvs []*http.Server
}

// openMCPProxy binds every listener, on the ports of the last run when they are free.
func (s *Server) openMCPProxy() (*mcpProxy, error) {
	file := filepath.Join(s.cfg.State, MCPPortsFile)
	var last mcpPorts
	if b, err := os.ReadFile(file); err == nil {
		_ = json.Unmarshal(b, &last) // unreadable: fresh ports
	}
	p := &mcpProxy{s: s, lns: map[string]net.Listener{}}
	for which, port := range map[string]int{proto.MCPAgent: last.Agent, proto.MCPDB: last.DB, proto.MCPScript: last.Script} {
		ln, err := listenLoopback(port)
		if err != nil {
			p.close()
			return nil, err
		}
		p.lns[which] = ln
	}
	doc, err := json.Marshal(mcpPorts{Agent: p.port(proto.MCPAgent), DB: p.port(proto.MCPDB), Script: p.port(proto.MCPScript)})
	if err == nil {
		err = renameio.WriteFile(file, doc, 0o600)
	}
	if err != nil {
		p.close()
		return nil, err
	}
	return p, nil
}

// listenLoopback binds 127.0.0.1:port; a port taken meanwhile falls back to a fresh one.
func listenLoopback(port int) (net.Listener, error) {
	if port > 0 {
		if ln, err := net.Listen("tcp", fmt.Sprintf("127.0.0.1:%d", port)); err == nil {
			return ln, nil
		}
	}
	return net.Listen("tcp", "127.0.0.1:0")
}

func (p *mcpProxy) port(which string) int { return p.lns[which].Addr().(*net.TCPAddr).Port }

func (p *mcpProxy) close() {
	for _, srv := range p.srvs {
		_ = srv.Close()
	}
	for _, ln := range p.lns {
		_ = ln.Close()
	}
}

// serve starts one HTTP server per listener; Close ends them.
func (p *mcpProxy) serve() {
	for which, ln := range p.lns {
		srv := &http.Server{Handler: p.handler(which), ReadHeaderTimeout: 10 * time.Second}
		p.srvs = append(p.srvs, srv)
		p.s.wg.Add(1)
		go func() {
			defer p.s.wg.Done()
			if err := srv.Serve(ln); err != nil && !errors.Is(err, http.ErrServerClosed) {
				p.s.log.Error("mcp proxy stopped", "which", which, "err", err.Error())
			}
		}()
	}
}

func (p *mcpProxy) handler(which string) http.Handler {
	return &httputil.ReverseProxy{
		Rewrite: func(r *httputil.ProxyRequest) {
			r.SetURL(&url.URL{Scheme: "http", Host: "kira-desktop"})
			r.Out.Host = r.In.Host
		},
		FlushInterval: -1, // Streamable HTTP holds server-sent streams open
		Transport: &http.Transport{
			DialContext: func(ctx context.Context, _, _ string) (net.Conn, error) { return p.dial(ctx, which) },
			// One stream per request: a desktop that restarted takes its streams with it, and a
			// request on a reused dead one would surface as an offline answer.
			DisableKeepAlives: true,
		},
		ErrorHandler: func(w http.ResponseWriter, _ *http.Request, err error) {
			w.Header().Set("Content-Type", "application/json")
			w.WriteHeader(http.StatusServiceUnavailable)
			_, _ = w.Write([]byte(OfflineBody))
		},
	}
}

var errDesktopOffline = errors.New("desktop offline")

// dial opens an MCPDial stream to the desktop link.
func (p *mcpProxy) dial(ctx context.Context, which string) (net.Conn, error) {
	desk := p.s.desk.get()
	if desk == nil {
		return nil, errDesktopOffline
	}
	st, err := desk.mux.OpenStream()
	if err != nil {
		return nil, errDesktopOffline
	}
	br := bufio.NewReader(st)
	_ = st.SetDeadline(time.Now().Add(mcpDialTimeout))
	var reply proto.Message
	if err = proto.WriteFrame(st, &proto.MCPDial{Which: which}); err == nil {
		reply, err = proto.ReadFrame(br)
	}
	if _, ok := reply.(*proto.MCPReady); err != nil || !ok {
		_ = st.Close()
		return nil, errDesktopOffline
	}
	_ = st.SetDeadline(time.Time{})
	return bufConn{Conn: st, r: br}, nil
}

// bufConn reads through r, which may already hold bytes that followed MCPReady.
type bufConn struct {
	net.Conn
	r *bufio.Reader
}

func (b bufConn) Read(p []byte) (int, error) { return b.r.Read(p) }
