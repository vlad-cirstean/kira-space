package model

// opKinds are the op log's kinds; 'ddl' is absent on purpose (the legacy 'ddl' to 'definition'
// coercion is dropped).
var opKinds = map[string]bool{
	"connect": true, "disconnect": true, "children": true, "describe": true, "definition": true,
	"test": true, "read": true, "count": true, "mutate": true, "execute": true, "transfer": true,
	// the op log's first connectionless op kind (internal/httpclient via bridge/http.go).
	"http": true,
	// an exec run (kubectl, curl or an unclassified command), connectionless like http.
	"exec": true,
	// A gRPC unary or server-streaming call (internal/grpcclient via bridge/grpc.go).
	"grpc":          true,
	"schemaColumns": true, "keyTypes": true,
	// the pre-connect script's startup wait (Router.RunPreconnect).
	"preconnect": true,
	// a catalog probe older versions ran for the table list; kept so their log rows still read.
	// v0.5 minor bump: drop.
	"tables": true,
}

var opSources = map[string]bool{"user": true, "mcp": true}

// ValidOpSource reports whether v is a known op source.
func ValidOpSource(v string) bool { return opSources[v] }

// ValidOpKind reports whether v is a known op kind.
func ValidOpKind(v string) bool { return opKinds[v] }
