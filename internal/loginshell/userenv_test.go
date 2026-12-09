package loginshell

import (
	"os"
	"path/filepath"
	"reflect"
	"strings"
	"testing"
)

func TestUserEnvMerge(t *testing.T) {
	tests := []struct {
		name   string
		base   []string
		probed map[string]string
		want   []string
	}{
		{
			name:   "login PATH first, base appended without duplicates, empties dropped",
			base:   []string{"PATH=/usr/bin::/opt/kira/bin:/b", "SHELL=/bin/zsh", "HOME=/h"},
			probed: map[string]string{"PATH": "/a::/usr/bin:/b"},
			want:   []string{"SHELL=/bin/zsh", "HOME=/h", "PATH=/a:/usr/bin:/b:/opt/kira/bin"},
		},
		{
			name:   "base KUBECONFIG and GOPATH win, probed fills a missing name",
			base:   []string{"KUBECONFIG=/base/kube", "GOPATH=/base/go", "SHELL=/bin/zsh"},
			probed: map[string]string{"KUBECONFIG": "/login/kube", "GOPATH": "/login/go", "BUN_INSTALL": "/login/bun"},
			want:   []string{"KUBECONFIG=/base/kube", "GOPATH=/base/go", "SHELL=/bin/zsh", "BUN_INSTALL=/login/bun"},
		},
		{
			name:   "SHELL filled only when absent",
			base:   []string{"HOME=/h"},
			probed: map[string]string{},
			want:   []string{"HOME=/h", "SHELL=/fill"},
		},
		{
			name: "failed probe keeps base plus SHELL",
			base: []string{"PATH=/usr/bin", "GIT_DIR=/x"},
			want: []string{"PATH=/usr/bin", "GIT_DIR=/x", "SHELL=/fill"},
		},
	}
	for _, tc := range tests {
		t.Run(tc.name, func(t *testing.T) {
			if got := mergeUserEnv(tc.base, tc.probed, "/fill"); !reflect.DeepEqual(got, tc.want) {
				t.Fatalf("got %v, want %v", got, tc.want)
			}
		})
	}
}

func TestUserEnvProbe(t *testing.T) {
	dir := t.TempDir()
	tools := filepath.Join(dir, "tools")
	if err := os.Mkdir(tools, 0o755); err != nil {
		t.Fatal(err)
	}
	fake := filepath.Join(dir, "fakesh")
	script := "#!/bin/sh\necho rc noise\nPATH=\"" + tools + ":$PATH\"; export PATH\nexec /bin/sh -c \"$4\"\n"
	if err := os.WriteFile(fake, []byte(script), 0o755); err != nil {
		t.Fatal(err)
	}
	base := []string{"PATH=/usr/bin:/bin", "SHELL=" + fake, "HOME=" + dir}

	u := NewUserEnv(UserEnvOptions{Base: func() []string { return base }, Probe: true})
	if got := u.Current(); !reflect.DeepEqual(got, base) {
		t.Fatalf("Current before Start = %v, want base", got)
	}
	got := envValue(u.Env(), "PATH")
	if !strings.HasPrefix(got, tools+":") {
		t.Fatalf("PATH = %q, want %s first", got, tools)
	}
	if got := envValue(u.Current(), "PATH"); !strings.HasPrefix(got, tools+":") {
		t.Fatalf("Current after resolve PATH = %q", got)
	}
}
