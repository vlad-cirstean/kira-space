package claude

import (
	"slices"
	"testing"
)

func TestAPIHostsCloudExactOnly(t *testing.T) {
	env := map[string]string{
		"CLAUDE_CODE_USE_BEDROCK": "1", "AWS_REGION": "eu-west-1",
		"CLAUDE_CODE_USE_VERTEX": "1", "CLOUD_ML_REGION": "us-east5",
	}
	exact, suffixes := (&Provider{}).APIHosts(func(k string) string { return env[k] })
	for _, s := range suffixes {
		if s == "amazonaws.com" || s == "googleapis.com" {
			t.Fatalf("cloud suffix %q admits every service of the cloud", s)
		}
	}
	for _, h := range []string{"bedrock-runtime.eu-west-1.amazonaws.com", "us-east5-aiplatform.googleapis.com"} {
		if !slices.Contains(exact, h) {
			t.Fatalf("missing %q in %v", h, exact)
		}
	}
	env["AWS_REGION"] = "x.evil.com/"
	exact, _ = (&Provider{}).APIHosts(func(k string) string { return env[k] })
	if slices.ContainsFunc(exact, func(h string) bool { return len(h) > 0 && h[0] == 'b' }) {
		t.Fatalf("malformed region shaped a host: %v", exact)
	}
}
