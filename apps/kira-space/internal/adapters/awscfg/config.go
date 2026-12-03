// Package awscfg holds what sqs and s3 share: client-config resolution and error mapping.
package awscfg

import (
	"context"
	"net/url"

	"github.com/aws/aws-sdk-go-v2/aws"
	awsconfig "github.com/aws/aws-sdk-go-v2/config"
	"github.com/aws/aws-sdk-go-v2/credentials"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// Resolved is what both adapters need from a ResolvedConnectionConfig before constructing their
// own SDK client.
type Resolved struct {
	AWS          aws.Config
	BaseEndpoint string // "" when the connection has no options.endpoint override
}

// Resolve builds the client config for both modes. kindLabel ("sqs" | "s3") prefixes the endpoint-override log line.
func Resolve(ctx context.Context, cfg model.ResolvedConnectionConfig, kindLabel string, log func(level, message string)) (Resolved, error) {
	var region string
	var opts []func(*awsconfig.LoadOptions) error

	if cfg.Mode == "uri" && cfg.URI != nil {
		// url.Parse is permissive (a malformed string parses with empty Host); the emptiness check below
		// carries the "could not parse" case.
		u, err := url.Parse(*cfg.URI)
		if err != nil || u.Hostname() == "" {
			return Resolved{}, mapConfigError("could not parse the connection URI")
		}
		region = u.Hostname()
		if u.User != nil {
			password, hasPassword := u.User.Password()
			if u.User.Username() != "" {
				if !hasPassword || password == "" {
					return Resolved{}, mapConfigError("an access key needs a secret key; add the password or drop the access key")
				}
				opts = append(opts, awsconfig.WithCredentialsProvider(
					credentials.NewStaticCredentialsProvider(u.User.Username(), password, ""),
				))
			}
		}
	} else {
		if cfg.Database == nil || *cfg.Database == "" {
			return Resolved{}, mapConfigError(`a region is required (the "database" field)`)
		}
		region = *cfg.Database
		if cfg.Username != nil && *cfg.Username != "" {
			opts = append(opts, awsconfig.WithSharedConfigProfile(*cfg.Username))
		}
	}
	opts = append(opts, awsconfig.WithRegion(region))

	awsCfg, err := awsconfig.LoadDefaultConfig(ctx, opts...)
	if err != nil {
		// MapError classifies SharedConfigProfileNotExistError as E_AUTH; mapPlainError(err.Error()) would
		// lose the typed error.
		return Resolved{}, MapError(err)
	}

	baseEndpoint := ""
	if raw, ok := cfg.Options["endpoint"]; ok {
		if s, ok := raw.(string); ok && s != "" {
			baseEndpoint = s
			log("info", kindLabel+": overriding endpoint to "+s)
		}
	}

	return Resolved{AWS: awsCfg, BaseEndpoint: baseEndpoint}, nil
}

// mapConfigError is for a pre-connect configuration failure — a malformed URI or a missing region
// — that never reaches the network at all.
func mapConfigError(message string) *adapters.Error {
	return adapters.New(adapters.CodeConnect, message, nil)
}
