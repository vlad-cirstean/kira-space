package s3

import (
	"context"

	"github.com/aws/aws-sdk-go-v2/aws"
	"github.com/aws/aws-sdk-go-v2/service/s3"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters/awscfg"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// connect builds the S3 client from the config.
func connect(ctx context.Context, cfg model.ResolvedConnectionConfig, log func(level, message string)) (*s3.Client, error) {
	resolved, err := awscfg.Resolve(ctx, cfg, "s3", log)
	if err != nil {
		return nil, err
	}
	return s3.NewFromConfig(resolved.AWS, func(o *s3.Options) {
		if resolved.BaseEndpoint != "" {
			o.BaseEndpoint = aws.String(resolved.BaseEndpoint)
			o.UsePathStyle = true
		}
	}), nil
}
