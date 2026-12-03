package kafka

import (
	"context"
	"crypto/tls"
	"errors"
	"net"
	"net/url"
	"strconv"
	"time"

	"github.com/twmb/franz-go/pkg/kadm"
	"github.com/twmb/franz-go/pkg/kgo"
	"github.com/twmb/franz-go/pkg/sasl/plain"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

const connectTimeout = 10 * time.Second // client.ts's CONNECT_TIMEOUT_MS

// connect is client.ts's connectKafka: resolve host/port/credentials, kgo.NewClient, Client.Ping (bounded
// probe; admin.connect() alone proves nothing), kadm.NewClient. opts is returned so read.go builds its
// ephemeral client from the same options. resolveTLSOpt is split out to unit-test the sslmode vocabulary.
func resolveTLSOpt(cfg model.ResolvedConnectionConfig) (ssl bool, skipVerify bool, err error) {
	sslmode, sslEnabled, err := adapters.ParseSSLMode(cfg.Options, "kafka", "require", "prefer", "verify-full", "verify-none", "insecure")
	if err != nil || !sslEnabled {
		return false, false, err
	}
	return true, adapters.SkipsVerification(sslmode), nil
}

// closeOnError runs call and closes cl when it fails or ctx ends first. franz-go's request wait
// does not watch ctx while a broker withholds its response, so a cancelled Connect would block
// until the request timeout; closing the client fails the pending request. A cancelled ctx returns
// E_CANCELLED at once, without waiting for call.
func closeOnError(ctx context.Context, cl *kgo.Client, call func() error) error {
	errc := make(chan error, 1)
	go func() { errc <- call() }()
	select {
	case err := <-errc:
		if err != nil {
			cl.Close()
		}
		return err
	case <-ctx.Done():
		go cl.Close()
		return adapters.CheckCancelled(ctx)
	}
}

// brokerEndpoint resolves the seed broker and optional SASL pair from a URI or discrete fields.
func brokerEndpoint(cfg model.ResolvedConnectionConfig) (host string, port int, username, password string, err error) {
	if cfg.Mode == "uri" && cfg.URI != nil && *cfg.URI != "" {
		// url.Parse is permissive where client.ts's `new URL` throws (a malformed string still
		// "parses" with an empty Host) — the emptiness check below, not a parse error, is what
		// carries the "could not parse the connection URI" case (mirrors awscfg.Resolve's own
		// documented asymmetry).
		u, err := url.Parse(*cfg.URI)
		if err != nil || u.Hostname() == "" {
			return "", 0, "", "", mapError(errors.New("could not parse the connection URI"))
		}
		host = u.Hostname()
		port = 9092
		if p := u.Port(); p != "" {
			if n, err := strconv.Atoi(p); err == nil {
				port = n
			}
		}
		if u.User != nil {
			username = u.User.Username()
			password, _ = u.User.Password()
		}
	} else {
		host = "localhost"
		if cfg.Host != nil && *cfg.Host != "" {
			host = *cfg.Host
		}
		port = 9092
		if cfg.Port != nil {
			port = *cfg.Port
		}
		if cfg.Username != nil {
			username = *cfg.Username
		}
		if cfg.Password != nil {
			password = *cfg.Password
		}
	}
	return host, port, username, password, nil
}

func connect(ctx context.Context, cfg model.ResolvedConnectionConfig, log func(level, message string)) (*kgo.Client, *kadm.Client, []kgo.Opt, error) {
	host, port, username, password, err := brokerEndpoint(cfg)
	if err != nil {
		return nil, nil, nil, err
	}

	ssl, skipVerify, err := resolveTLSOpt(cfg)
	if err != nil {
		return nil, nil, nil, err
	}

	opts := []kgo.Opt{
		kgo.SeedBrokers(net.JoinHostPort(host, strconv.Itoa(port))),
		kgo.ClientID("kira-studio"),
		kgo.DialTimeout(connectTimeout),
		// E14: franz-go's idempotent producing defaults on where librdkafka's defaults off.
		// Matching librdkafka's default is the conservative, behaviour-preserving choice — kept
		// regardless of what a test container (which sets the replication factor to 1) would show
		// (KF-4(e)).
		kgo.DisableIdempotentWrite(),
	}
	if ssl {
		opts = append(opts, kgo.DialTLSConfig(&tls.Config{InsecureSkipVerify: skipVerify})) //nolint:gosec // explicit opt-out via verify-none/insecure, not the default
	}
	// SASL/PLAIN only when username and password are both non-empty. franz-go's plain.Auth refuses locally
	// on an empty half, an error mapError would not classify as auth; one half missing connects
	// anonymously.
	halfFilledCreds := (username == "") != (password == "")
	if username != "" && password != "" {
		opts = append(opts, kgo.SASL(plain.Auth{User: username, Pass: password}.AsMechanism()))
	}
	// A half-filled pair no longer fails up front: ConnectionDialog.vue pairs username/password on
	// one row, so a PLAINTEXT broker with a stray, half-typed credential must still connect
	// anonymously, ignoring it — dial without SASL (the branch above skips it for a half-filled
	// pair, same as an empty pair) and let the dial itself decide.
	if halfFilledCreds {
		log("warn", "kafka: half-filled username/password ignored (both are required for SASL/PLAIN)")
	}

	cl, err := kgo.NewClient(opts...)
	if err != nil {
		return nil, nil, nil, mapError(err)
	}
	if err := closeOnError(ctx, cl, func() error { return cl.Ping(ctx) }); err != nil {
		// Only when the anonymous dial fails like a SASL broker refusing missing credentials
		// (*kgo.ErrFirstReadEOF, confirmed on SASL_PLAINTEXT) is a half-filled pair the likely cause:
		// surface E_AUTH. ErrFirstReadEOF has three indistinguishable sources (also TLS misconfiguration,
		// severed connection), so the message lists possibilities.
		if halfFilledCreds {
			var firstReadEOF *kgo.ErrFirstReadEOF
			if errors.As(err, &firstReadEOF) {
				return nil, nil, nil, adapters.New(adapters.CodeAuth,
					"kafka: connection closed immediately after a half-filled username/password — "+
						"the broker may require SASL/PLAIN authentication (needs both a username and "+
						"a password), TLS, or the connection was otherwise refused", nil)
			}
		}
		return nil, nil, nil, mapError(err)
	}
	return cl, kadm.NewClient(cl), opts, nil
}
