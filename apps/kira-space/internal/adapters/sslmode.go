package adapters

// Shared sslmode vocabulary check for the TLS-capable adapters. Each adapter keeps its own tls.Config;
// those differ by driver.

// ParseSSLMode: missing, "" or "disable" means no TLS. Anything outside accepted fails loudly with
// "<engine>: unknown sslmode"; a typo must never fall back to plaintext.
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

// SkipsVerification reports whether mode is the "skip certificate verification" escape hatch redis,
// mongo and kafka's own sslmode vocabularies agree on — verify-none/insecure.
func SkipsVerification(mode string) bool {
	return mode == "verify-none" || mode == "insecure"
}
