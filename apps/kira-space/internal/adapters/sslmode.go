package adapters

// Shared sslmode vocabulary check for TLS-capable adapters; each keeps its own tls.Config, which
// differs by driver.

// ParseSSLMode: missing, "" or "disable" means no TLS; anything unknown fails "<engine>: unknown
// sslmode", never falling back to plaintext.
func ParseSSLMode(options map[string]any, engine string, accepted ...string) (mode string, enabled bool, err error) {
	raw, ok := options["sslmode"].(string)
	if !ok || raw == "" || raw == "disable" {
		return "", false, nil
	}
	for _, a := range accepted {
		if raw == a {
			return raw, true, nil
		}
	}
	return "", false, New(CodeConnect, engine+`: unknown sslmode "`+raw+`"`, nil)
}

// SkipsVerification reports the verify-none/insecure escape hatch that redis, mongo and kafka's
// sslmode vocabularies share.
func SkipsVerification(mode string) bool {
	return mode == "verify-none" || mode == "insecure"
}
