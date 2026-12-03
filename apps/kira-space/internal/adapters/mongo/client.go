package mongo

import (
	"context"
	"crypto/tls"
	"net"
	"net/url"
	"strconv"
	"strings"
	"time"

	mongodriver "go.mongodb.org/mongo-driver/v2/mongo"
	"go.mongodb.org/mongo-driver/v2/mongo/options"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

const connectTimeout = 10 * time.Second

// ClientHandle is the connected client plus its default database.
type ClientHandle struct {
	Client *mongodriver.Client
	// DefaultDatabase is the database named by the connection's config, if any; the console's fallback target.
	DefaultDatabase *string
}

// Connect opens one pooled *mongo.Client per adapter instance; the driver pool handles concurrency.
func Connect(ctx context.Context, cfg model.ResolvedConnectionConfig, log func(level, message string)) (*ClientHandle, error) {
	// The dialog's URI builder already spells the mongodb scheme and the secret is re-injected: driver-ready as is.
	uri := ""
	if cfg.Mode == "uri" && cfg.URI != nil && *cfg.URI != "" {
		uri = *cfg.URI
	} else {
		uri = buildURIFromFields(cfg)
	}

	clientOpts := options.Client().
		ApplyURI(uri).
		SetConnectTimeout(connectTimeout).
		SetServerSelectionTimeout(connectTimeout).
		SetDriverInfo(&options.DriverInfo{Name: "kira-studio"})

	if adapters.IsLaneConfig(cfg.Options) {
		clientOpts.SetMaxPoolSize(adapters.LanePoolSize)
	}

	sslmode, sslEnabled, err := adapters.ParseSSLMode(cfg.Options, "mongodb", "require", "prefer", "verify-full", "verify-none", "insecure")
	if err != nil {
		return nil, err
	}
	if sslEnabled {
		tlsConfig, err := tlsConfigForSslmode(sslmode)
		if err != nil {
			return nil, err
		}
		clientOpts.SetTLSConfig(tlsConfig)
	}

	// mongo.Connect (v2) is lazy — it validates and parses options but opens no socket.
	client, err := mongodriver.Connect(clientOpts)
	if err != nil {
		return nil, mapError(err)
	}

	var defaultDatabase *string
	if cfg.Mode == "uri" && cfg.URI != nil && *cfg.URI != "" {
		defaultDatabase = databaseFromURI(*cfg.URI)
	} else {
		defaultDatabase = cfg.Database
	}

	return &ClientHandle{Client: client, DefaultDatabase: defaultDatabase}, nil
}

// tlsConfigForSslmode: require, prefer and verify-full all verify (unlike Postgres "require"), since
// unverified TLS accepts any certificate. verify-none/insecure opts out.
func tlsConfigForSslmode(sslmode string) (*tls.Config, error) {
	switch sslmode {
	case "require", "prefer", "verify-full":
		return &tls.Config{}, nil
	case "verify-none", "insecure":
		return &tls.Config{InsecureSkipVerify: true}, nil //nolint:gosec // explicit opt-out, not the default
	default:
		// An unrecognized sslmode must fail loudly, not fall back to plaintext.
		return nil, adapters.New(adapters.CodeConnect, `mongodb: unknown sslmode "`+sslmode+`"`, nil)
	}
}

func buildURIFromFields(cfg model.ResolvedConnectionConfig) string {
	host := "localhost"
	if cfg.Host != nil && *cfg.Host != "" {
		host = *cfg.Host
	}
	port := 27017
	if cfg.Port != nil {
		port = *cfg.Port
	}
	auth := ""
	if cfg.Username != nil && *cfg.Username != "" {
		// The driver decodes userinfo with url.PathUnescape; QueryEscape writes "+" for a space and breaks auth.
		var userinfo *url.Userinfo
		if cfg.Password != nil && *cfg.Password != "" {
			userinfo = url.UserPassword(*cfg.Username, *cfg.Password)
		} else {
			userinfo = url.User(*cfg.Username)
		}
		auth = userinfo.String() + "@"
	}
	db := "/"
	if cfg.Database != nil && *cfg.Database != "" {
		db = "/" + url.QueryEscape(*cfg.Database)
	}
	// The URI path is defaultauthdb and sets authSource too: a user created in `admin` could not authenticate in fields mode.
	if src, ok := cfg.Options["authSource"].(string); ok && src != "" {
		db += "?authSource=" + url.QueryEscape(src)
	}
	// net.JoinHostPort brackets an IPv6 literal; a bare "%s:%d" produces an invalid address.
	return "mongodb://" + auth + net.JoinHostPort(host, strconv.Itoa(port)) + db
}

// databaseFromURI returns the database named in the URI path.
func databaseFromURI(uri string) *string {
	u, err := url.Parse(uri)
	if err != nil {
		return nil
	}
	db := strings.TrimPrefix(u.Path, "/")
	if db == "" {
		return nil
	}
	return &db
}
