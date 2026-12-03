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

// connect resolves host, port and credentials, then kgo.NewClient, a bounded Client.Ping (admin.connect()
// alone proves nothing) and kadm.NewClient. opts is returned for read.go's ephemeral clients. resolveTLSOpt
// is split out to test sslmode.
func resolveTLSOpt(cfg model.ResolvedConnectionConfig) (ssl bool, skipVerify bool, err error) {
	sslmode, sslEnabled, err := adapters.ParseSSLMode(cfg.Options, "kafka", "require", "prefer", "verify-full", "verify-none", "insecure")
	if err != nil || !sslEnabled {
		return false, false, err
	}
	return true, adapters.SkipsVerification(sslmode), nil
}

// closeOnError closes cl when call fails or ctx ends first: franz-go does not watch ctx while a broker
// withholds a response, so a cancelled Connect would block until the request timeout. A cancelled ctx
// returns E_CANCELLED at once.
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
		// url.Parse is permissive (a malformed string parses with empty Host), so the emptiness check below
		// carries the "could not parse" case, as in awscfg.Resolve.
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
		// franz-go enables idempotent producing where librdkafka does not; matching librdkafka is the
		// conservative choice, kept even though a single-replica test container would not show it.
		kgo.DisableIdempotentWrite(),
	}
	if ssl {
		opts = append(opts, kgo.DialTLSConfig(&tls.Config{InsecureSkipVerify: skipVerify})) //nolint:gosec // explicit opt-out via verify-none/insecure, not the default
	}
	// SASL/PLAIN only when username and password are both non-empty: plain.Auth refuses locally on an empty
	// half, which mapError would not classify as auth. A missing half connects anonymously.
	halfFilledCreds := (username == "") != (password == "")
	if username != "" && password != "" {
		opts = append(opts, kgo.SASL(plain.Auth{User: username, Pass: password}.AsMechanism()))
	}
	// A half-filled pair (ConnectionDialog.vue pairs the fields) must still connect anonymously on a
	// PLAINTEXT broker: dial without SASL and let the dial decide.
	if halfFilledCreds {
		log("warn", "kafka: half-filled username/password ignored (both are required for SASL/PLAIN)")
	}

	cl, err := kgo.NewClient(opts...)
	if err != nil {
		return nil, nil, nil, mapError(err)
	}
	if err := closeOnError(ctx, cl, func() error { return cl.Ping(ctx) }); err != nil {
		// Only an anonymous dial failing like a SASL refusal (*kgo.ErrFirstReadEOF, confirmed on
		// SASL_PLAINTEXT) points to a half-filled pair: surface E_AUTH. ErrFirstReadEOF also comes from TLS
		// misconfiguration and severed connections, so the message lists possibilities.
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
