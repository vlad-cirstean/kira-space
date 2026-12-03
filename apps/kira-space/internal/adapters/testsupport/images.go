package testsupport

import (
	"os"
	"regexp"
	"strings"
)

// ImageFor returns the container image for kind.
func ImageFor(kind, pinned string) string {
	v := strings.TrimSpace(os.Getenv("KIRA_COMPAT_IMAGE_" + strings.ToUpper(kind)))
	if v == "" {
		return pinned
	}
	return v
}

// ServerMajor returns kind's resolved image tag major ("17" for postgres:17-alpine), "" without a
// leading number.
func ServerMajor(kind, pinned string) string {
	image := ImageFor(kind, pinned)
	// Strip a "@sha256:..." digest first; a digest-only pin yields "".
	if i := strings.Index(image, "@"); i >= 0 {
		image = image[:i]
	}
	_, tag, ok := strings.Cut(lastSegment(image), ":")
	if !ok {
		return ""
	}
	tag, _, _ = strings.Cut(tag, "-")
	end := 0
	for end < len(tag) && tag[end] >= '0' && tag[end] <= '9' {
		end++
	}
	return tag[:end]
}

// lastSegment isolates "name:tag" from registry and path segments, so a registry host:port is not
// the tag separator.
func lastSegment(image string) string {
	if i := strings.LastIndex(image, "/"); i >= 0 {
		return image[i+1:]
	}
	return image
}

// VersionPattern builds the ServerVersion regexp: "^PostgreSQL 17\." for major "17", else
// "^<prefix> \d+\.".
func VersionPattern(prefix, major string) *regexp.Regexp {
	digits := `\d+`
	if major != "" {
		digits = regexp.QuoteMeta(major)
	}
	return regexp.MustCompile(`^` + regexp.QuoteMeta(prefix) + ` ` + digits + `\.`)
}

// PostgresServerMajor and siblings bind ServerMajor to each kind's pinned image.
func PostgresServerMajor() string   { return ServerMajor("postgres", defaultPostgresImage) }
func MysqlServerMajor() string      { return ServerMajor("mysql", mysqlImage) }
func MariaServerMajor() string      { return ServerMajor("mariadb", mariaImage) }
func ClickHouseServerMajor() string { return ServerMajor("clickhouse", clickhouseImage) }
func MongoServerMajor() string      { return ServerMajor("mongo", MongoImage) }
func RedisServerMajor() string      { return ServerMajor("redis", RedisImage) }

// pinned is the ordered kind-to-image table behind Images and ImageOf.
var pinned = []struct{ kind, image string }{
	{"postgres", defaultPostgresImage},
	{"mysql", mysqlImage},
	{"mariadb", mariaImage},
	{"clickhouse", clickhouseImage},
	{"redis", RedisImage},
	{"mongo", MongoImage},
	{"kafka", kafkaImage},
	{"localstack", LocalStackImage},
}

// Images lists every fixture image via ImageFor, the source for scripts/pull-test-images.sh.
func Images() []string {
	out := make([]string, 0, len(pinned))
	for _, p := range pinned {
		out = append(out, ImageFor(p.kind, p.image))
	}
	return out
}

// ImageOf returns kind's image via ImageFor; false for an unknown kind.
func ImageOf(kind string) (string, bool) {
	for _, p := range pinned {
		if p.kind == kind {
			return ImageFor(p.kind, p.image), true
		}
	}
	return "", false
}
