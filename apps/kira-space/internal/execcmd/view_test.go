package execcmd

import (
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"
)

// viewCorpus holds at least one accepted line per verb of every table renderer (TestViewEveryVerb checks).
var viewCorpus = []string{
	"kubectl --context kind-dev get pod -n web -o wide",
	"kubectl --context kind-dev describe pod web-1",
	"kubectl --context kind-dev logs web-1 -c app --tail 20 --since 5m",
	"kubectl api-resources -o name --context kind-dev",
	"kubectl config get-contexts",
	"kubectl config current-context",
	"kubectl --context kind-dev top pod -A",
	"kubectl --context kind-dev rollout status deployment/web",
	"kubectl --context kind-dev rollout history deployment/web",
	"kubectl --context kind-dev apply -f d.yaml -n web",
	"kubectl --context kind-dev scale deployment/orders-api --replicas 3 -n orders",
	"kubectl --context kind-dev rollout restart deployment/web",
	"kubectl --context kind-dev rollout undo deployment/web",
	"kubectl --context kind-dev rollout pause deployment/web",
	"kubectl --context kind-dev rollout resume deployment/web",
	"kubectl --context kind-dev delete pod web-1 -n web",
	"kubectl --context kind-dev exec web-1 -c app -- sh -c 'ls /'",
	"docker --context c ps -a -f status=exited",
	"docker --context c images",
	"docker --context c context show", "docker --context c image inspect alpine", "docker --context c network ls",
	"docker --context c volume prune -f", "docker --context c network create n1", "docker --context c image ls",
	"docker --context c network rm n1", "docker --context c volume inspect cache",
	"docker --context c logs web --tail 5",
	"docker --context c inspect web",
	"docker --context c top web",
	"docker --context c port web",
	"docker --context c stats --no-stream",
	"docker --context c info",
	"docker --context c version",
	"docker --context c volume ls",
	"docker --context c network inspect bridge",
	"docker --context c image history alpine",
	"docker --context c context ls",
	"docker --context c start web",
	"docker --context c stop web",
	"docker --context c restart web",
	"docker --context c pull alpine",
	"docker --context c tag alpine alpine:2",
	"docker --context c build -t app:1 ./data",
	"docker --context c volume create cache",
	"docker --context c run --rm -v ./data:/data:ro alpine ls /data",
	"docker --context c exec -e A=1 web ls -la",
	"docker --context c rm -f web",
	"docker --context c rmi alpine",
	"docker --context c kill web",
	"docker --context c volume rm cache",
	"docker --context c system prune -f",
	"docker --context c image prune -f -a",
	"docker --context c network prune -f",
	"gh pr list -s open -L 5 -R acme/api",
	"gh issue view 3 -R acme/api",
	"gh issue reopen 3 -R acme/api", "gh issue close 3 -R acme/api", "gh pr view 3 -R acme/api", "gh run cancel 9 -R acme/api",
	"gh run view 9 -R acme/api", "gh issue create -t T -b B -R acme/api", "gh issue list -R acme/api", "gh run list -R acme/api",
	"gh release view -R acme/api", "gh pr comment 3 -b hi -R acme/api", "gh issue edit 3 -t T -R acme/api", "gh pr reopen 3 -R acme/api",
	"gh pr diff 3 --name-only -R acme/api",
	"gh pr checks 3 -R acme/api",
	"gh workflow list -R acme/api",
	"gh release list -R acme/api",
	"gh repo view --json name -R acme/api",
	"gh api repos/a/b/issues -X DELETE -f title=x",
	"gh pr create -t T -b B -R acme/api",
	"gh issue comment 3 -b hi -R acme/api",
	"gh pr edit 3 --add-label bug -R acme/api",
	"gh pr close 3 -R acme/api",
	"gh pr ready 3 -R acme/api",
	"gh pr review 3 --approve -R acme/api",
	"gh run rerun 9 --failed -R acme/api",
	"gh workflow run ci.yml --ref main -R acme/api",
	"gh pr merge 12 --squash -R acme/api",
	"gh issue delete 3 --yes -R acme/api",
	"git status", "git diff --stat", "git log --oneline -n 5", "git show HEAD", "git blame a.go", "git grep foo",
	"git rev-parse HEAD", "git merge-base a b", "git ls-files", "git ls-tree HEAD", "git describe", "git rev-list HEAD", "git shortlog",
	"git branch", "git branch -m old new", "git branch -D old", "git tag", "git tag v1", "git tag -d v1",
	"git worktree list", "git worktree add ../x -b feat", "git worktree prune", "git -C /w worktree remove --force /w/x",
	"git remote -v", "git stash list", "git stash show", "git stash push -m wip", "git stash apply", "git stash pop",
	"git stash branch nb", "git stash drop", "git stash clear",
	"git add a.go", "git rm --cached a.go", "git mv a.go b.go", "git restore --staged a.go", "git commit -m 'fix: a b'",
	"git switch -c feat", "git checkout -b feat", "git merge --squash feat", "git cherry-pick abc123", "git revert abc123",
	"git fetch origin", "git pull --ff-only", "git push -u origin feat", "git push --delete origin feat", "git clean -f -d -x",
}

func viewOfLine(t *testing.T, wt, line string) (Result, View) {
	t.Helper()
	s, err := Parse(line, wt)
	if err != nil {
		t.Fatalf("%s: %v", line, err)
	}
	argv := s.Stages[0][0].Argv
	ent, ok := Lookup(argv[0])
	if !ok {
		t.Fatalf("no entry for %s", argv[0])
	}
	res, err := ent.Render(argv, RenderCtx{Worktree: wt})
	if err != nil {
		t.Fatalf("%s: render: %v", line, err)
	}
	v, ok := ViewOf(res)
	if !ok {
		t.Fatalf("%s: no view", line)
	}
	return res, v
}

func viewWorktree(t *testing.T) string {
	wt := t.TempDir()
	for _, f := range []string{"d.yaml", "a.go"} {
		if err := os.WriteFile(filepath.Join(wt, f), []byte("x"), 0o644); err != nil {
			t.Fatal(err)
		}
	}
	if err := os.Mkdir(filepath.Join(wt, "data"), 0o755); err != nil {
		t.Fatal(err)
	}
	return wt
}

// joined rebuilds the one-line text of tokens: a space before each token that does not Join.
func joined(v View) string {
	var sb strings.Builder
	for i, tk := range v.Tokens {
		if i > 0 && !tk.Join {
			sb.WriteByte(' ')
		}
		sb.WriteString(tk.Text)
	}
	return sb.String()
}

// sum is a compact token list: `kind:text`, `+` before a joined token, `⏎` before a wrapped one.
func sum(v View) string {
	var out []string
	for _, tk := range v.Tokens {
		s := string(tk.Kind) + ":" + tk.Text
		if tk.Join {
			s = "+" + s
		}
		if tk.Wrap {
			s = "⏎" + s
		}
		out = append(out, s)
	}
	return strings.Join(out, " ")
}

func TestViewEveryVerb(t *testing.T) {
	wt := viewWorktree(t)
	covered := map[string]bool{}
	for _, line := range viewCorpus {
		res, v := viewOfLine(t, wt, line)
		if joined(v) != v.Raw {
			t.Errorf("%s: tokens %q differ from raw %q", line, joined(v), v.Raw)
		}
		ent, _ := Lookup(res.Binary)
		for i, f := range v.Fields {
			if fieldLabels[f.ID] == "" || f.Label != fieldLabels[f.ID] || len(f.Values) == 0 {
				t.Errorf("%s: field %q has no label or no value", line, f.ID)
			}
			if f.ID == "action" && i != 0 {
				t.Errorf("%s: action is not the first field", line)
			}
		}
		words := strings.Fields(line)
		for key := range verbKeys(ent.Renderer) {
			kw := strings.Fields(key)
			for i := range words {
				if i+len(kw) <= len(words) && strings.Join(words[i:i+len(kw)], " ") == key {
					covered[res.Binary+" "+key] = true
				}
			}
		}
	}
	for _, e := range Entries() {
		for key := range verbKeys(e.Renderer) {
			if !covered[e.Binary+" "+key] {
				t.Errorf("%s %s has no corpus line", e.Binary, key)
			}
		}
	}
}

func TestViewTokens(t *testing.T) {
	wt := viewWorktree(t)
	tests := []struct{ line, want string }{
		{"kubectl --context acme-staging scale deployment/orders-api --replicas 3 -n orders",
			"bin:kubectl flag:--context value:acme-staging verb:scale arg:deployment/orders-api ⏎flag:--replicas value:3 ⏎flag:-n value:orders"},
		{"kubectl --context c exec web-1 -c app -- sh -c 'ls /'",
			"bin:kubectl flag:--context value:c verb:exec arg:web-1 ⏎flag:-c value:app ⏎sep:-- cmd:sh cmd:-c cmd:'ls /'"},
		{"docker --context colima run --rm -v ./data:/data:ro alpine ls /data",
			"bin:docker flag:--context value:colima verb:run ⏎flag:--rm ⏎flag:-v path:./data +sep:: +path:/data +sep:: +value:ro ⏎arg:alpine cmd:ls cmd:/data"},
		{"docker --context c ps -a -f status=exited",
			"bin:docker flag:--context value:c verb:ps ⏎flag:-a ⏎flag:-f value:status=exited"},
		{"docker --context c rm -f web",
			"bin:docker flag:--context value:c verb:rm ⏎flag:-f ⏎arg:web"},
		{"gh pr merge 12 --squash -R acme/api",
			"bin:gh verb:pr verb:merge arg:12 ⏎flag:--squash ⏎flag:-R value:acme/api"},
		{"gh api repos/a/b/issues -X DELETE",
			"bin:gh verb:api arg:repos/a/b/issues ⏎flag:-X value:DELETE"},
		{"git -C /w worktree remove --force /w/x",
			"bin:git flag:-C path:/w verb:worktree verb:remove ⏎flag:--force ⏎path:/w/x"},
		{"git commit -m 'fix: a b'", "bin:git verb:commit ⏎flag:-m value:'fix: a b'"},
		{"git branch -m old new", "bin:git verb:branch ⏎flag:-m ⏎arg:old arg:new"},
		{"git clean -f -d -x", "bin:git verb:clean ⏎flag:-f ⏎flag:-d ⏎flag:-x"},
	}
	for _, tc := range tests {
		_, v := viewOfLine(t, wt, tc.line)
		got := sum(v)
		// drop the part of the sum the case does not pin: git -C carries no group
		if got != tc.want {
			t.Errorf("%s\n got: %s\nwant: %s", tc.line, got, tc.want)
		}
	}
}

// lines is the raw view's lines: tokens joined, a break before each wrapped token.
func lines(v View) []string {
	var out []string
	var cur strings.Builder
	for i, tk := range v.Tokens {
		if tk.Wrap {
			out = append(out, cur.String())
			cur.Reset()
		} else if i > 0 && !tk.Join {
			cur.WriteByte(' ')
		}
		cur.WriteString(tk.Text)
	}
	return append(out, cur.String())
}

func TestViewRawLines(t *testing.T) {
	wt := viewWorktree(t)
	tests := []struct {
		line string
		want []string
	}{
		{"kubectl --context acme-staging scale deployment/orders-api -n default --replicas 3",
			[]string{"kubectl --context acme-staging scale deployment/orders-api", "-n default", "--replicas 3"}},
		{"docker --context colima run --rm -v ./data:/data:ro -p 8080:80 alpine ls /data",
			[]string{"docker --context colima run", "--rm", "-v ./data:/data:ro", "-p 8080:80", "alpine ls /data"}},
		{"git -C /w worktree remove --force /w/x", []string{"git -C /w worktree remove", "--force", "/w/x"}},
		{"git commit -a -m 'fix: a b'", []string{"git commit", "-a", "-m 'fix: a b'"}},
		{"kubectl --context c exec web-1 -c app -- sh -c 'ls /'",
			[]string{"kubectl --context c exec web-1", "-c app", "-- sh -c 'ls /'"}},
		{"kubectl --context c get pods -n x web-1", []string{"kubectl --context c get pods", "-n x", "web-1"}},
		{"gh pr merge 12 --squash -R acme/api", []string{"gh pr merge 12", "--squash", "-R acme/api"}},
		{"kubectl --context c get pods", []string{"kubectl --context c get pods"}},
	}
	for _, tc := range tests {
		_, v := viewOfLine(t, wt, tc.line)
		if got := lines(v); !slices.Equal(got, tc.want) {
			t.Errorf("%s\n got: %q\nwant: %q", tc.line, got, tc.want)
		}
	}
	p, err := classify(t, "kubectl --context c apply -f k.yaml -n default > out.txt", wt)
	if err != nil {
		t.Fatal(err)
	}
	v, _ := ViewOf(p.Stages[0][0])
	want := []string{"kubectl --context c apply", "-f k.yaml", "-n default", "> out.txt"}
	if got := lines(v); !slices.Equal(got, want) {
		t.Errorf("redirect lines: got %q want %q", got, want)
	}
}

func TestViewNotes(t *testing.T) {
	wt := viewWorktree(t)
	note := func(line, id string) string {
		_, v := viewOfLine(t, wt, line)
		for _, f := range v.Fields {
			if f.ID == id {
				return f.Values[0].Note
			}
		}
		t.Fatalf("%s: no field %s", line, id)
		return ""
	}
	for _, tc := range []struct{ line, id, want string }{
		{"docker --context c run --rm -v ./data:/data:ro alpine ls", "autoRemove", "filesystem is lost"},
		{"docker --context c run -v ./data:/data:ro alpine ls", "mounts", ""},
		{"docker --context c run -v ./data:/data alpine ls", "mounts", "change these host files"},
		{"docker --context c rm -f web", "force", "without stopping"},
		{"docker --context c ps -f status=exited", "filter", ""},
		{"gh pr merge 12 --squash -R acme/api", "mergeMethod", "one commit"},
		{"kubectl --context c scale deployment/a --replicas 0", "replicas", "Scales to zero"},
		{"kubectl --context c scale deployment/a --replicas 3", "replicas", ""},
		{"git -C /w worktree remove --force /w/x", "force", "uncommitted"},
		{"git clean -f -d -x", "ignored", ".gitignore"},
		{"git branch -D old", "forceDelete", "not merged"},
	} {
		if got := note(tc.line, tc.id); !strings.Contains(got, tc.want) || (tc.want == "" && got != "") {
			t.Errorf("%s %s: note %q, want %q", tc.line, tc.id, got, tc.want)
		}
	}
}

// A fact the value already draws carries tone only; a note repeated by a later value of its field is blanked.
func TestViewNoteDedupe(t *testing.T) {
	wt := viewWorktree(t)
	_, v := viewOfLine(t, wt, "docker --context c run -v ./data:/data:ro -v ./a.go:/a -v ./d.yaml:/d alpine ls")
	var vals []FieldValue
	for _, f := range v.Fields {
		if f.ID == "mounts" {
			vals = f.Values
		}
	}
	if len(vals) != 3 || vals[0].Note != "" || vals[0].Tone != ToneOK ||
		vals[1].Note == "" || vals[1].Tone != ToneWarn || vals[2].Note != "" || vals[2].Tone != ToneWarn {
		t.Errorf("mount notes: %+v", vals)
	}
	_, v = viewOfLine(t, wt, "gh api repos/a/b/issues -X DELETE")
	if m := v.Fields[2]; m.ID != "method" || m.Values[0].Note != "" || m.Values[0].Tone != ToneError {
		t.Errorf("method: %+v", m)
	}
}

func TestViewCurlMasks(t *testing.T) {
	wt := viewWorktree(t)
	cases := []struct{ line, secret string }{
		{"curl -H 'Authorization: Bearer abcdef123' https://a.test/x", "abcdef123"},
		{"curl -H 'X-Api-Key: plainvalue' https://a.test/x", "plainvalue"},
		{"curl -H 'Cookie: session=s3cr3tval' https://a.test/x", "s3cr3tval"},
		{"curl -H 'X-Custom: sk-live123456' https://a.test/x", "sk-live123456"},
		{"curl -X POST --data-urlencode 'api_token=hunter2hunter2' https://a.test/x", "hunter2hunter2"},
	}
	for _, tc := range cases {
		_, v := viewOfLine(t, wt, tc.line)
		if strings.Contains(v.Raw, tc.secret) || strings.Contains(joined(v), tc.secret) || strings.Contains(fieldSum(v), tc.secret) {
			t.Errorf("%s leaks %q: %s", tc.line, tc.secret, v.Raw)
		}
		if !strings.Contains(v.Raw, maskText) {
			t.Errorf("%s: no mask in raw %q", tc.line, v.Raw)
		}
	}
	_, v := viewOfLine(t, wt, "curl -H 'Authorization: Bearer {{secret.tok}}' https://a.test/x")
	if !strings.Contains(sum(v), "var:{{secret.tok}}") || !strings.Contains(v.Raw, "{{secret.tok}}") || strings.Contains(v.Raw, maskText) {
		t.Errorf("secret reference must stay a name: %s", sum(v))
	}
}

func TestOutsideNotes(t *testing.T) {
	for _, tc := range []struct {
		argv []string
		want []string // flag=arg: arg is the spelling as written
	}{
		{strings.Fields("kubectl delete pod web-1 --grace-period=0 --force --context kind-dev"), []string{"--grace-period=--grace-period", "--force=--force"}},
		{strings.Fields("kubectl delete pod web-1 --grace-period 0"), []string{"--grace-period=--grace-period"}},
		{strings.Fields("docker run --privileged alpine"), []string{"--privileged=--privileged"}},
		{strings.Fields("kubectl delete pod web-1 --grace-period 30"), nil},
		{strings.Fields("docker run --network host alpine"), []string{"--network=--network"}},
		{strings.Fields("git push -f origin main"), []string{"--force=-f"}},
	} {
		var got []string
		for _, n := range OutsideNotes(tc.argv) {
			got = append(got, n.Flag+"="+n.Arg)
		}
		if strings.Join(got, ",") != strings.Join(tc.want, ",") {
			t.Errorf("%v: notes %v, want %v", tc.argv, got, tc.want)
		}
	}
}

// OutsideView walks a literal argv: verb words only for a registered binary, a flag's next word as its value
// unless the table knows the flag as boolean, `=` splits, `--` starts the inner command, redirects follow.
func TestOutsideView(t *testing.T) {
	tests := []struct {
		line  string
		lines []string
		sum   string // substring of the token summary
	}{
		{"kubectl delete pod web-1 --grace-period=0 --force --context kind-dev",
			[]string{"kubectl delete pod web-1", "--grace-period=0", "--force", "--context kind-dev"},
			"bin:kubectl verb:delete arg:pod arg:web-1 ⏎flag:--grace-period +sep:= +number:0 ⏎flag:--force ⏎flag:--context value:kind-dev"},
		{"docker --context c run --privileged -v /a:/b alpine sh",
			[]string{"docker --context c run", "--privileged", "-v /a:/b", "alpine sh"},
			"flag:--context value:c verb:run ⏎flag:--privileged ⏎flag:-v value:/a:/b ⏎arg:alpine arg:sh"},
		{"git push --force origin main", []string{"git push", "--force origin", "main"}, "verb:push ⏎flag:--force value:origin ⏎arg:main"},
		{"terraform apply -auto-approve", []string{"terraform apply", "-auto-approve"}, "bin:terraform arg:apply ⏎flag:-auto-approve"},
		{"kubectl exec web -it -- sh -c 'ls /'", []string{"kubectl exec web", "-it", "-- sh -c 'ls /'"}, "⏎sep:-- cmd:sh cmd:-c cmd:'ls /'"},
		{"kubectl get pods -A web-1", []string{"kubectl get pods", "-A", "web-1"}, "⏎flag:-A ⏎arg:web-1"},
		{"terraform plan > out.txt", []string{"terraform plan > out.txt"}, "sep:> path:out.txt"},
	}
	wt := t.TempDir()
	for _, tc := range tests {
		s, err := Parse(tc.line, wt)
		if err != nil {
			t.Fatalf("%s: %v", tc.line, err)
		}
		v := OutsideView(s.Stages[0][0])
		if got := lines(v); !slices.Equal(got, tc.lines) {
			t.Errorf("%s\n got: %q\nwant: %q", tc.line, got, tc.lines)
		}
		if got := sum(v); !strings.Contains(got, tc.sum) {
			t.Errorf("%s: tokens %s\n lack %s", tc.line, got, tc.sum)
		}
		if len(v.Fields) != 0 {
			t.Errorf("%s: outside view has fields", tc.line)
		}
	}
}

func TestShellQuote(t *testing.T) {
	for in, want := range map[string]string{"": "''", "a b": "'a b'", "it's": `'it'\''s'`, "$HOME": "'$HOME'", "a/b-c.d:e": "a/b-c.d:e"} {
		if got := ShellQuote(in); got != want {
			t.Errorf("ShellQuote(%q) = %s, want %s", in, got, want)
		}
	}
}

func TestFlagsOneWord(t *testing.T) {
	wt := viewWorktree(t)
	for _, tc := range []struct{ line, want string }{
		{"kubectl --context c get pod -Aoyaml", `"-Aoyaml": write each flag as its own word (-A -o yaml)`},
		{"kubectl --context c get pod -Ao yaml", `"-Ao": write each flag as its own word (-A -o FMT)`},
		{"kubectl --context c logs web --tail 5 -n3", `"-n3": write each flag as its own word (-n 3)`},
		{"docker --context c ps -aq", `unknown flag -aq`},
		{"gh pr list -R acme/api -- x", `"--": not used by gh`},
	} {
		s, err := Parse(tc.line, wt)
		if err != nil {
			t.Fatalf("%s: %v", tc.line, err)
		}
		ent, _ := Lookup(s.Stages[0][0].Argv[0])
		if _, err := ent.Render(s.Stages[0][0].Argv, RenderCtx{Worktree: wt}); err == nil || !strings.Contains(err.Error(), tc.want) {
			t.Errorf("%s: err %v, want %q", tc.line, err, tc.want)
		}
	}
}

// fieldSum is a compact field list: `id=v1|v2`, `id` alone for a boolean that is on, `!` after a value with a note.
func fieldSum(v View) string {
	var out []string
	for _, f := range v.Fields {
		var vals []string
		for _, val := range f.Values {
			s := partsText(val.Parts)
			if val.Note != "" {
				s += "!"
			}
			vals = append(vals, s)
		}
		switch {
		case len(f.Values) == 1 && len(f.Values[0].Parts) == 0 && f.Values[0].Note != "":
			out = append(out, f.ID+"!")
		case len(f.Values) == 1 && len(f.Values[0].Parts) == 0:
			out = append(out, f.ID)
		default:
			out = append(out, f.ID+"="+strings.Join(vals, "|"))
		}
	}
	return strings.Join(out, " ")
}

// fieldParts is the compact token list of the first value of field id.
func fieldParts(v View, id string) string {
	for _, f := range v.Fields {
		if f.ID == id {
			return sum(View{Tokens: f.Values[0].Parts})
		}
	}
	return ""
}

func TestViewFields(t *testing.T) {
	wt := viewWorktree(t)
	tests := []struct{ line, want string }{
		{"kubectl --context acme-staging scale deployment/orders-api -n default --replicas 3",
			"action=scale resource=deployment/orders-api namespace=default replicas=3"},
		{"kubectl --context c exec web-1 -- sh -c 'ls /'", "action=exec pod=web-1 command=sh -c 'ls /'"},
		{"docker --context colima run --rm -v ./data:/data:ro -p 8080:80 -e LOG=debug --network web alpine ls /data",
			"action=run image=alpine command=ls /data ports=8080:80! env=LOG=debug! network=web mounts=./data:/data:ro autoRemove!"},
		{"docker --context c ps -a -f status=exited", "action=ps filter=status=exited all"},
		{"docker --context c rm -f web", "action=rm container=web force!"},
		{"docker --context c run -p 127.0.0.1:8080:80/tcp alpine ls", "action=run image=alpine command=ls ports=127.0.0.1:8080:80/tcp!"},
		{"kubectl --context c get pods,svc", "action=get kind=pods,svc"},
		{"gh pr merge 12 --squash --delete-branch -R acme/api", "action=pr merge pullRequest=12 mergeMethod=squash! deleteBranch!"},
		{"gh api repos/a/b/issues -X DELETE", "action=api endpoint=repos/a/b/issues method=DELETE"},
		{"git -C /w worktree remove --force /w/x", "action=worktree remove path=/w/x force!"},
		{"git commit -a -m 'fix: a b'", "action=commit all message=fix: a b"},
		{"git branch -m old new", "action=branch branch=old|new move"},
		{"git clean -f -d -x", "action=clean force! directories! ignored!"},
		{"gh pr merge 12 --auto --delete-branch --squash -R acme/api", "action=pr merge pullRequest=12 mergeMethod=squash! deleteBranch! autoMerge!"},
		{"kubectl --context c get pods --show-labels -o wide -A -l app=web", "action=get kind=pods selector=app=web allNamespaces! output=wide showLabels"},
		{"docker --context c image prune -f -a", "action=image prune force! all!"},
		{"curl -X POST https://a.test/x -L -d '{}'", "followRedirects!"},
		{"docker --context c run -e TOKEN=sk-live123456 alpine ls", "action=run image=alpine command=ls env=TOKEN=••••!"},
	}
	for _, tc := range tests {
		_, v := viewOfLine(t, wt, tc.line)
		if got := fieldSum(v); got != tc.want {
			t.Errorf("%s\n got: %s\nwant: %s", tc.line, got, tc.want)
		}
	}
	_, pv := viewOfLine(t, wt, "docker --context c run -p 127.0.0.1:8080:80/tcp alpine ls")
	if got := fieldParts(pv, "ports"); got != "value:127.0.0.1 +sep:: +number:8080 +sep:: +number:80 +sep:/ +value:tcp" {
		t.Errorf("port parts: %s", got)
	}
	_, kv := viewOfLine(t, wt, "kubectl --context c get pods,svc")
	if got := fieldParts(kv, "kind"); got != "value:pods +sep:, +value:svc" {
		t.Errorf("kind parts: %s", got)
	}
	p, err := classify(t, "kubectl --context c get pods -n web > out.txt", wt)
	if err != nil {
		t.Fatal(err)
	}
	v, _ := ViewOf(p.Stages[0][0])
	if got := fieldSum(v); got != "action=get kind=pods namespace=web writesTo=out.txt" {
		t.Errorf("redirect fields: %s", got)
	}
}

func TestViewOutAndTitle(t *testing.T) {
	wt := t.TempDir()
	p, err := classify(t, "kubectl --context dev get pods -n web > out.txt", wt)
	if err != nil {
		t.Fatal(err)
	}
	res := p.Stages[0][0]
	v, ok := ViewOf(res)
	if !ok || !strings.HasSuffix(v.Raw, " > out.txt") {
		t.Fatalf("%+v %v", v, ok)
	}
	if got := fieldSum(v); !strings.HasSuffix(got, " writesTo=out.txt") {
		t.Fatalf("fields %s", got)
	}
	if got := p.Title(); got != "kubectl get pods" {
		t.Fatalf("title %q", got)
	}
	if got := (Plan{Outside: true}).Title(); got != "Run unclassified command" {
		t.Fatalf("outside title %q", got)
	}
	if c, err := classify(t, "curl -X POST https://api.test/x -d '{}'", ""); err != nil || c.Title() != "POST api.test" {
		t.Fatalf("curl title %q %v", c.Title(), err)
	}
}
