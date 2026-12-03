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

const connectTimeout = 10 * time.Second

// resolveTLSOpt verifies TLS by default, unlike Postgres "require"; verify-none and insecure opt
// out, for a broker with a self-signed or internal-CA certificate.
func resolveTLSOpt(cfg model.ResolvedConnectionConfig) (ssl bool, skipVerify bool, err error) {
	sslmode, sslEnabled, err := adapters.ParseSSLMode(cfg.Options, "kafka", "require", "prefer", "verify-full", "verify-none", "insecure")
	if err != nil || !sslEnabled {
		return false, false, err
	}
	return true, adapters.SkipsVerification(sslmode), nil
}

// closeOnError closes cl on ctx end, since franz-go ignores ctx while a broker stalls.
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

// brokerEndpoint resolves the seed broker and optional SASL pair from URI or fields.
func brokerEndpoint(cfg model.ResolvedConnectionConfig) (host string, port int, username, password string, err error) {
	if cfg.Mode == "uri" && cfg.URI != nil && *cfg.URI != "" {
		// url.Parse accepts malformed strings with empty Host, so the check below catches "could
		// not parse".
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

// connect: kgo.NewClient, a bounded Ping (admin.connect() proves nothing), kadm.NewClient; opts is
// returned for read.go.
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
		// Match librdkafka, which does not enable idempotent producing as franz-go does.
		kgo.DisableIdempotentWrite(),
	}
	if ssl {
		opts = append(opts, kgo.DialTLSConfig(&tls.Config{InsecureSkipVerify: skipVerify})) //nolint:gosec // explicit opt-out via verify-none/insecure, not the default
	}
	// SASL/PLAIN only with both username and password: plain.Auth refuses an empty half locally,
	// unclassified by mapError.
	halfFilledCreds := (username == "") != (password == "")
	if username != "" && password != "" {
		opts = append(opts, kgo.SASL(plain.Auth{User: username, Pass: password}.AsMechanism()))
	}
	// A half-filled pair dials without SASL, so PLAINTEXT brokers still connect.
	if halfFilledCreds {
		log("warn", "kafka: half-filled username/password ignored (both are required for SASL/PLAIN)")
	}

	cl, err := kgo.NewClient(opts...)
	if err != nil {
		return nil, nil, nil, mapError(err)
	}
	if err := closeOnError(ctx, cl, func() error { return cl.Ping(ctx) }); err != nil {
		// Only an anonymous *kgo.ErrFirstReadEOF dial failure surfaces E_AUTH; it has other causes,
		// listed in the message.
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
