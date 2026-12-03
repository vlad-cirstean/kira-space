package grpcclient

import (
	"context"
	"crypto/tls"
	"crypto/x509"
	"fmt"
	"regexp"
	"sort"
	"strings"
	"time"

	"google.golang.org/grpc"
	"google.golang.org/grpc/connectivity"
	"google.golang.org/grpc/credentials"
	"google.golang.org/grpc/credentials/insecure"
	"google.golang.org/grpc/metadata"

	"github.com/kirathecat/kira-studio/internal/fileservice"
)

// Target is a normalised dial target and the TLS decision that goes with it.
type Target struct {
	// Dial is passed to grpc.NewClient: a bare host:port, or a resolver-scheme target (dns:///, unix://, ...) untouched.
	Dial string
	// TLS is the effective decision after a recognised web scheme overrides the caller's toggle: a URL-shaped target is
	// what users coming from the HTTP tab next door type.
	TLS bool
}

// grpcResolverSchemes are real gRPC resolver schemes, passed through untouched and never stripped as web schemes.
var grpcResolverSchemes = []string{"dns://", "unix://", "unix-abstract://", "passthrough://"}

// webSchemes maps a web scheme prefix to the TLS decision it implies; the prefixes are mutually exclusive, so order is moot.
var webSchemes = map[string]bool{
	"https://": true,
	"grpcs://": true,
	"http://":  false,
	"grpc://":  false,
}

// NormalizeTarget normalises raw into a dial target and TLS decision; a recognised web scheme in raw overrides
// tlsRequested, the caller's own toggle.
func NormalizeTarget(raw string, tlsRequested bool) (Target, error) {
	trimmed := strings.TrimSpace(raw)
	if trimmed == "" {
		return Target{}, BadRequest("a target is required")
	}

	for _, scheme := range grpcResolverSchemes {
		if strings.HasPrefix(trimmed, scheme) {
			// A real resolver scheme is passed through with no host:port validation, which would misfire on unix:///tmp/a.sock.
			return Target{Dial: trimmed, TLS: tlsRequested}, nil
		}
	}

	rest := trimmed
	tls := tlsRequested
	for scheme, impliesTLS := range webSchemes {
		if strings.HasPrefix(trimmed, scheme) {
			rest, tls = trimmed[len(scheme):], impliesTLS
			break
		}
	}

	if i := strings.IndexAny(rest, "/?#"); i != -1 {
		return Target{}, BadRequest(fmt.Sprintf(
			"a gRPC target is a host and port, not a URL — remove %q", rest[i:]))
	}
	if rest == "" {
		return Target{}, BadRequest("a target is required")
	}

	if !strings.Contains(rest, ":") {
		if tls {
			rest += ":443"
		} else {
			return Target{}, BadRequest("a plaintext target needs an explicit port")
		}
	}

	return Target{Dial: rest, TLS: tls}, nil
}

// dialConn builds one *grpc.ClientConn per call (grpc.NewClient is lazy, so this costs microseconds). InsecureSkipVerify
// is never offered: verification is always on with TLS, with only a plaintext toggle and an optional CA file.
func dialConn(ctx context.Context, target string, tlsCfg TLSConfig) (*grpc.ClientConn, error) {
	norm, err := NormalizeTarget(target, tlsCfg.Enabled)
	if err != nil {
		return nil, err
	}

	var creds credentials.TransportCredentials
	if norm.TLS {
		conf := &tls.Config{ServerName: tlsCfg.ServerName}
		if tlsCfg.CAFile != "" {
			pem, err := fileservice.Host().ReadFile(tlsCfg.CAFile)
			if err != nil {
				return nil, BadRequest("could not read CA file: " + err.Error())
			}
			pool := x509.NewCertPool()
			if !pool.AppendCertsFromPEM(pem) {
				return nil, BadRequest(tlsCfg.CAFile + " does not contain a valid PEM certificate")
			}
			conf.RootCAs = pool
		}
		creds = credentials.NewTLS(conf)
	} else {
		creds = insecure.NewCredentials()
	}

	conn, err := grpc.NewClient(norm.Dial, grpc.WithTransportCredentials(creds))
	if err != nil {
		return nil, Transport(err.Error())
	}
	if err := awaitReady(ctx, conn, norm.Dial); err != nil {
		_ = conn.Close()
		return nil, err
	}
	return conn, nil
}

// defaultDialTimeout bounds TCP connect plus the HTTP/2 handshake; grpc-go's own 20 s ends in a bare transport error.
// A var so tests can lower it.
var defaultDialTimeout = 5 * time.Second

// awaitReady blocks until conn is READY. A refused connection (TRANSIENT_FAILURE) returns nil: the
// RPC then fails fast with grpc-go's own Unavailable text, which bridge/grpc.go maps to sentences.
func awaitReady(ctx context.Context, conn *grpc.ClientConn, target string) error {
	wait := defaultDialTimeout
	dialCtx, cancel := context.WithTimeout(ctx, wait)
	defer cancel()
	conn.Connect()
	for state := conn.GetState(); state != connectivity.Ready; state = conn.GetState() {
		if state == connectivity.TransientFailure || state == connectivity.Shutdown {
			return nil
		}
		if !conn.WaitForStateChange(dialCtx, state) {
			if ctx.Err() != nil {
				return Cancelled("request was cancelled")
			}
			return Timeout(fmt.Sprintf("no response from %s within %s: the server accepted the connection but did not complete the gRPC handshake", target, wait))
		}
	}
	return nil
}

// metadataKeyPattern is gRPC's legal metadata-key alphabet, checked up front so a typo reads as our sentence, not
// grpc-go's opaque "contains illegal characters".
var metadataKeyPattern = regexp.MustCompile(`^[0-9a-z._-]+$`)

// withMetadata attaches resolved metadata to ctx, lowercasing keys; an illegal key is refused as E_BAD_REQUEST,
// not left to grpc-go's codes.Internal at send time.
func withMetadata(ctx context.Context, pairs []MetaPair) (context.Context, error) {
	if len(pairs) == 0 {
		return ctx, nil
	}
	md := metadata.MD{}
	for _, p := range pairs {
		key := strings.ToLower(strings.TrimSpace(p.Name))
		if key == "" {
			continue
		}
		if !metadataKeyPattern.MatchString(key) {
			return ctx, BadRequest(fmt.Sprintf(
				"%q is not a valid metadata key — gRPC allows lowercase letters, digits, -, _ and .", p.Name))
		}
		if !strings.HasSuffix(key, "-bin") && !printableASCII(p.Value) {
			return ctx, BadRequest(fmt.Sprintf(
				"the value of %q has characters gRPC cannot send in a plain key — use printable ASCII, or end the key in -bin to send raw bytes", key))
		}
		md.Append(key, p.Value)
	}
	return metadata.NewOutgoingContext(ctx, md), nil
}

// printableASCII is the alphabet gRPC allows in the value of a key that does not end in -bin.
func printableASCII(v string) bool {
	for i := 0; i < len(v); i++ {
		if v[i] < 0x20 || v[i] > 0x7e {
			return false
		}
	}
	return true
}

// mdToPairs projects a metadata.MD into the wire shape, sorted for determinism.
func mdToPairs(md metadata.MD) []MetaPair {
	if len(md) == 0 {
		return nil
	}
	keys := make([]string, 0, len(md))
	for k := range md {
		keys = append(keys, k)
	}
	sort.Strings(keys)
	out := make([]MetaPair, 0, len(md))
	for _, k := range keys {
		for _, v := range md[k] {
			out = append(out, MetaPair{Name: k, Value: v})
		}
	}
	return out
}
