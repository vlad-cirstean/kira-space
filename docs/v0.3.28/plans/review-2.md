# v0.3.28 code review, round 2 of 2

Base `4a9850e9f` (origin/main, v0.3.27). Head `7e7be3362`. Scope: full chapter diff `4a9850e9f..7e7be3362`
(380 commits, 1376 files), round 1 fixes (`612fcee57`, `54872ff40`) and P795 Part 3/4 reviewed hardest.
Reviewer reports only; fixer acts. Round 1 findings F1-F8 not repeated except where the fix is incomplete
(R2, R3, R4).

Ranked most severe first.

## R1 (important) a redirect writes the worktree's `.git` and other files the sandbox denies

`execcmd/parse.go:161-188`: `InsideWorktree` only checks the path stays under the session folder. Nothing
refuses `.git` (pointer file of a linked worktree, or the main checkout's `.git/` dir with `config`, `hooks/`,
`refs/`) or the Kira-owned task files (`ade/taskfolder.go:17`: `README.md`, `task.yaml`, `state.yaml`).
`execcmd.ApplyRedirect` (`run.go:86`) writes there through `fileservice.Host()`, outside the sandbox. The
sandbox profile denies exactly these writes (`internal/agentsandbox/profile.go:206-207`: worktree `.git`,
`gitdir`, `commondir`, `config.worktree`; main `.git` only state files). `ade/gitintercept.go:113-116` already
treats repo-controlled git config as a sandbox escape (hooks off for exec), so the threat is in scope.

Round 1 F3 fix made git honour `> FILE` (`dbmcp/exec_git.go:132`), and git write defaults to allow
(`execcmd/git.go:331`), so no card is raised. Scenario, sandboxed task in a linked worktree: agent writes
`x/HEAD`, `x/config` (`[core] fsmonitor = <shell command>`), `x/objects/`, `x/refs/` in its worktree (allowed
by the sandbox), commits a message `gitdir: <wt>/x`, then sends `git log -1 --format=%s > .git` with effect
write. Allowed silently; the pointer now names the agent's git dir. The next git spawn Kira runs in that
worktree (reconcile, inventory, status) runs outside the sandbox and git runs `core.fsmonitor` through the
shell. Same through kubectl/docker/gh (`execcmd.Run`) and curl redirects, and `>> .git/config` when the session
folder is a main checkout. Fix: `InsideWorktree` (or `walker.redirect`) refuses any path with a `.git`
component and the Kira-owned task files; add parse and flow cases.

## R2 (important) raw gh commands escape deny rules: the probe target is not `HOST/OWNER/REPO`

`execcmd/outside.go:88-137` (`OutsideProbe`) returns the `-R`/`--repo` value as written. The table path
normalises it with `ghTarget` (`execcmd/gh.go:173,182-191`) to `github.com/acme/api`, and gh rules target
that form (ARCHITECTURE "docker and gh (P774)": rules target `HOST/OWNER/REPO`; flow rule
`github.com/acme/*` at `flows/dbmcpflow/exec_cli_test.go:409`). `Set.DeniesOutside` (`execrules/rules.go:271-291`)
then calls `matchesTarget` with `acme/api`; `globMatch("github.com/acme/*", "acme/api")` is false, and the
follow-up `Decide` misses too.

Scenario: owner rule `deny gh * on github.com/acme/*`. Agent sends `gh pr merge 7 -R acme/api --admin` (or
any flag outside the gh table) with `outsideSubset: true`. Probe target `acme/api`, known; no deny matches; the
raw card is raised and one approval runs what the rule denies. ARCHITECTURE:3192 says an approval never
overrides a deny. `TestOutsideProbe` case "gh attached short" pins the unnormalised `acme/api`. Fix: run gh
targets through `ghTarget` in the probe (and fix the test); add a gh case to `outsideHonorsDenyRules`.

## R3 (important) raw kubectl and docker: the lexical target and verb are not what runs

`execcmd/outside.go:88-137`. Two holes in the F4 fix, both reaching the raw card past a matching deny rule.

1. Target override flags. The probe trusts `--context` alone. kubectl `--cluster`, `--user`, `--server`/`-s`,
   `--kubeconfig` are not in the kubectl table (table longs: `all-namespaces container containers context
   dry-run filename kustomize namespace output previous replicas selector show-labels since tail
   to-revision`), so they are escapable grammar refusals (`table.go:313,343`) that fall back to raw
   (`dbmcp/exec_tools.go:200`). Scenario: rule `deny kubectl * on prod-*`; agent sends
   `kubectl --context dev --cluster prod-1 --user prod-1-admin delete pod web` with `outsideSubset`. Probe:
   target `dev`, known, not denied; kubectl deletes on the prod cluster with prod credentials from the
   user's kubeconfig. Fix: any of these flags (and docker `-H`/`--host`) makes the target unknown.
2. Verb misread. A flag the table does not know is assumed to take a value (`outside.go:115`,
   `outsideBool` false), so it swallows the real verb and a later word that names a table verb becomes the
   verb. kubectl global bools such as `--insecure-skip-tls-verify`, `--warnings-as-errors` are not in the
   table. Scenario: rule `deny kubectl delete on prod-1`; agent sends
   `kubectl --context prod-1 --insecure-skip-tls-verify delete pod get`. Probe verb `get`, target
   `prod-1`; the verb-specific deny is skipped at `rules.go:278` and `Decide(get, destructive)` finds none;
   kubectl deletes pod `get`. Fix: once an unknown-arity flag precedes the first verb word, the verb is
   unknown (empty, which already matches every verb).

Add both to `TestOutsideProbe` and `outsideHonorsDenyRules`.

## R4 (important) reserved branches are still pushed to and deleted through a qualified ref

`execcmd/git.go:18` (`reGitPush`) and `:1089-1100` accept `refs/heads/main` (and `heads/main`) as a push
source, destination or `--delete` name. `ade/gitintercept.go:463-467` (round 1 F2 fix) and `:589-596`
(`gateRemote`) compare the name as written with `reservedBranchText` (`ade/agenttools.go:299-316`), which
matches only the short name.

Scenario: `git push --delete origin refs/heads/main` from the main checkout or the task worktree passes the
gate ("belongs to the repo; it is never deleted" never fires) and the rules' git destructive default (ask, or
an owner allow) decides; remote `main` is deleted. `git push origin feat/x:refs/heads/main` pushes to `main`
the same way. The F2 test (`flows/adeflow/gitexecgate_test.go`, "reserved branches are never deleted from the
remote") covers only short names. Fix: refuse `refs/`- and `heads/`-qualified names in `gitPush` (or strip
`refs/heads/` / `heads/` before the reserved and live-row checks); add both cases.

## R5 (important) a redirect sidesteps the exec review hold

`execcmd.Run` (`run.go:80`) and the curl path (`dbmcp/exec_http.go:147-158`) write the redirect target inside
the `Recorder.Record` closure, before `r.deliver` (`exec_tools.go:599`, `exec_http.go:179`) applies the review
hold (`execReviewFor`, `exec_review.go:50`). The held result is then an empty stdout; the content already
sits in the worktree.

Scenario: owner turns on result review for kubectl (`dbMcp.execReview`) or sets a curl environment's
`agentReview` to `review`. Agent sends `kubectl get configmap app -n prod --context x -o yaml > cm.yaml`
(effect write, card approved) or `curl ... > out.json`. The review item holds "no output"; whether the owner
releases or denies it, the agent reads `cm.yaml`. Fix: refuse a redirect when `execReviewFor` holds the
result for that tool and effect (decided before spawn), or write the target only on release.

## R6 (important, performance) git exec holds the whole stdout in memory

`ade/gitintercept.go:117` runs git through `gitsession.RepoEntry.RunGit` (`gitsession/rungit.go:23-46`),
which uses `gitclient.Run`; its buffered path collects stdout in an unbounded `bytes.Buffer`
(`gitclient/runner.go:407`). `dbmcp/exec_git.go:148` cuts to `execOutputMax` only after. Every other exec
path keeps a 2 MiB tail (`execcmd.Run`, `toolexec.RunIOTail`, `TailBytes`). The git time cap is minutes
(`execcmd.CapFor`).

Scenario: agent sends `git log -p` (or `git log -p --all > history.txt`, now honoured) in a large monorepo:
hundreds of MB to GB held in the app process, then copied to a string (`string(res.Stdout)`, `:121`) and,
with a redirect, read back and rewritten. Fix: cap git exec stdout like `execcmd.Run` (tail plus `Truncated`
so `ApplyRedirect` refuses a cut file), or stream a redirect straight to its target.

## R7 (nit) select or keep with a redirect is refused for curl only

`dbmcp/exec_tools.go:228`: the new refusal is gated on `!notCurl`. kubectl, docker and gh with `select` and
`> FILE` still spawn, `execcmd.Run` empties stdout into the file, and `Select` runs on an empty body
(`exec_tools.go:570-575`): the agent gets "select failed ... its output is not returned" after the file was
written. Fix: drop the `!notCurl` term so the refusal covers every table path.

## R8 (nit) docker `-c` after the verb is read as a context

`execcmd/outside.go:82`: `-c` counts as docker's context flag at any position, but after `run`/`create` it
is `--cpu-shares`. Raw `docker run -c 512 -v /var/run/docker.sock:/s alpine` probes target `512`, known, and
`outsideGate` refuses with `no docker context "512"` (`exec_tools.go:484-487`). Fails closed, but refuses a
legitimate command. Fix: read docker's `-c`/`--context` only before the first verb word.

## R9 (nit) silent or misleading refusal texts from the round 1 fixes

- `dbmcp/exec_tools.go:556-557`: Secret stdout that does not parse on a non-zero exit is dropped with no
  word; the agent sees an empty stdout and cannot tell it was withheld. Add a note (as `RedactSecrets`' own
  "withheld" error text says).
- `dbmcp/exec_tools.go:498`: a raw curl command with any curl deny rule gets "Resend it in the exec list form
  with its target flag"; curl has no target flag (`outsideTargetFlags`, `outside.go:80-84`), so the probe
  never knows a curl target. Word the curl case as "Resend it in the exec list form".

## Areas found clean

- Round 1 fixes otherwise hold: F1 redaction on every exit code (`spawn`, flow `secretRedactedOnFailure`);
  F5 git `confirm` (`exec_git.go:101-107`, `TestGitExecConfirmAsks`); F6 reconcile skipped only for
  `GitRead` (every `GitRead` site in `execcmd/git.go` is a list/show/log/dry-run form; `remote show` touches
  no local ref); F7 gate test now asserts Kira's text and adds an idle-branch case; F8 `redirect_count`.
  `ApplyRedirect` is the only redirect writer (`writeRedirect` has one caller); curl writes the masked body
  (`agentapi/send.go:188`, `maskResult`), so no secret reaches the file.
- `outsideGate` runs before the card and after the wait; rule read errors fail closed; unregistered
  binaries skip it as documented.
- Migrations 0115-0121: 0121 rebuild mirrors 0092 (child first, FK cascade kept, no index or trigger lost on
  `proof_steps`/`proof_view_state`).
- Frontend P795 Part 3/4: `ExecFields`, `ExecNote`, `ExecRawLines`, `KeyValueList` `annotated` are
  `<script setup lang="ts">`, Tailwind only, shadcn-vue `Popover`/`Button`/`Badge`, no scoped style; subgrid
  columns match ARCHITECTURE:1478; UI spec `approvals-exec-layout.spec.ts` checks the same fixtures the flow
  contracts produce.
- Credential rule: no new token or key reads; `MinimalEnv` passes no credential variables.
- Minor-bump legacy rule: not triggered (patch release).
