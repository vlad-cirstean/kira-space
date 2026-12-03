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

// ServerMajor returns the major-version part of the image tag resolved for kind ("17" for postgres:17-alpine), or "" when
// the tag has no leading number (":latest", a digest pin).
func ServerMajor(kind, pinned string) string {
	image := ImageFor(kind, pinned)
	// A "@sha256:…" digest suffix is never the tag: strip it first so a digest-only pin falls through to "".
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

// lastSegment isolates the "name:tag" portion of an image reference from registry and namespace path segments, so a
// registry host:port prefix is never mistaken for the tag separator.
func lastSegment(image string) string {
	if i := strings.LastIndex(image, "/"); i >= 0 {
		return image[i+1:]
	}
	return image
}

// VersionPattern builds the ServerVersion assertion regexp: "^PostgreSQL 17\." for major "17", else "^<prefix> \d+\." when
// ServerMajor derived none.
func VersionPattern(prefix, major string) *regexp.Regexp {
	digits := `\d+`
	if major != "" {
		digits = regexp.QuoteMeta(major)
	}
	return regexp.MustCompile(`^` + regexp.QuoteMeta(prefix) + ` ` + digits + `\.`)
}

// PostgresServerMajor and its siblings are ServerMajor bound to each kind's pinned default image, so suites never
// duplicate the pinned literal.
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

// Images lists every image the fixtures start, resolved through ImageFor. One source for
// scripts/pull-test-images.sh.
func Images() []string {
	out := make([]string, 0, len(pinned))
	for _, p := range pinned {
		out = append(out, ImageFor(p.kind, p.image))
	}
	return out
}

// ImageOf returns the image for one kind, resolved through ImageFor. False for an unknown kind.
func ImageOf(kind string) (string, bool) {
	for _, p := range pinned {
		if p.kind == kind {
			return ImageFor(p.kind, p.image), true
		}
	}
	return "", false
}
