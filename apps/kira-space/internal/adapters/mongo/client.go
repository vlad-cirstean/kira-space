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

const connectTimeout = 10 * time.Second // client.ts's own CONNECT_TIMEOUT_MS

// ClientHandle is client.ts's MongoClientHandle.
type ClientHandle struct {
	Client *mongodriver.Client
	// DefaultDatabase is the database named by the connection's own config, if any — the
	// console's fallback target.
	DefaultDatabase *string
}

// Connect is client.ts's connectMongo. one pooled *mongo.Client per adapter instance — the
// driver's own internal pool handles concurrency, so there is no ConnSet/LRU analog to MariaDB's.
func Connect(ctx context.Context, cfg model.ResolvedConnectionConfig, log func(level, message string)) (*ClientHandle, error) {
	// The dialog's URI builder already spells the mongodb scheme and the secret is re-injected before this
	// runs: driver-ready as-is.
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

// tlsConfigForSslmode is the pure half of the sslmode switch. require/prefer/verify-full all verify (unlike
// Postgres "require"): unverified TLS accepts any certificate, including an attacker's, silently.
// verify-none/insecure is the explicit opt-out.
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
		// The driver decodes userinfo with url.PathUnescape; QueryEscape writes "+" for a space and breaks
		// auth. url.UserPassword matches PathUnescape.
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
	// The URI path is MongoDB's defaultauthdb and sets authSource too: a user created in `admin` could not
	// authenticate in fields mode ("Authentication failed"). authSource must be expressible separately.
	if src, ok := cfg.Options["authSource"].(string); ok && src != "" {
		db += "?authSource=" + url.QueryEscape(src)
	}
	// F13b: net.JoinHostPort brackets an IPv6 literal correctly — a bare "%s:%d" produces an invalid
	// address for one (Kafka's own adapter already does this correctly).
	return "mongodb://" + auth + net.JoinHostPort(host, strconv.Itoa(port)) + db
}

// databaseFromURI is the one field of uri.ts's parseConnectionUri this package needs.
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
