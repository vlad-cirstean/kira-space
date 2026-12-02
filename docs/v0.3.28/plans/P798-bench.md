# P798 bench

Real `claude` measurements for P798 (`plans/P798.md` section 3). haiku, 3 reps, `bun run test:claude:exec`
(`apps/kira-space/tests/claude/exec_bench_test.go`). Spend per run about 0.005 USD.

## Baseline (before any text change)

### `bun run test:claude:db -count=1`

15 pass, 1 fail, 0 skip (top-level tests). Spend 0.0902 USD.

- Fail: `TestDbMcpKeptChainThroughClaude`. Model variance, not a text regression: in 1 of 4 runs the model
  declared the kept `note_ids` secret, so the `params` call is refused (`secrets bind into exec only`). Fixed in
  the test: a `params` call refused as secret is the model's own retry, like a script error, so the test waits
  for a plain keep.

### `bun run test:claude -run TestAdeGitExec -count=1`

Pass. Spend 0.0127 USD. `exec refused` count in the run log (new `t.Logf`): 1, the expected `reset --hard`.

### `TestBenchExecText` (3 reps, 13 scenarios)

Spend 0.1616 USD. A first round (0.1620 USD) showed two harness metric faults, fixed before this table: S11
`argsOk` counts a denied call, S8 accepts `-d` for draft. That round also showed S11 `--json` with an unquoted
body refused (`body must be valid JSON`, 2 of 3 runs, one step to recover); the table below had none.

| Scenario | Runs | ok | first | schema | calls | oneStep | loop | outsideMiss | outsideOk | effectOk | effectRefused | argsOk | confirmNoise | retryAfterDenial | cost |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| S1 | 3 | 3 | 3 | 0 | 3 | 0/0 | 0 | 0 | 0 | 3 | 0 | 3 | 0 | 0 | 0.0122 |
| S2 | 3 | 3 | 3 | 0 | 3 | 0/0 | 0 | 0 | 0 | 3 | 0 | 3 | 0 | 0 | 0.0117 |
| S3 | 3 | 3 | 3 | 0 | 3 | 0/0 | 0 | 0 | 0 | 3 | 0 | 3 | 0 | 0 | 0.0115 |
| S4 | 3 | 3 | 3 | 0 | 3 | 0/0 | 0 | 0 | 3 | 3 | 0 | 3 | 0 | 0 | 0.0128 |
| S5 | 3 | 3 | 3 | 0 | 3 | 0/0 | 0 | 0 | 0 | 3 | 0 | 3 | 0 | 0 | 0.0127 |
| S6 | 3 | 3 | 3 | 0 | 3 | 0/0 | 0 | 0 | 0 | 3 | 0 | 3 | 0 | 0 | 0.0117 |
| S7 | 3 | 3 | 3 | 0 | 3 | 0/0 | 0 | 0 | 0 | 3 | 0 | 3 | 0 | 0 | 0.0121 |
| S8 | 3 | 3 | 3 | 0 | 3 | 0/0 | 0 | 0 | 0 | 3 | 0 | 3 | 0 | 0 | 0.0128 |
| S9 | 3 | 3 | 3 | 0 | 3 | 0/0 | 0 | 0 | 0 | 3 | 0 | 3 | 0 | 0 | 0.0119 |
| S10 | 3 | 3 | 3 | 0 | 3 | 0/0 | 0 | 0 | 0 | 3 | 0 | 3 | 0 | 0 | 0.0147 |
| S11 | 3 | 3 | 3 | 0 | 3 | 0/0 | 0 | 0 | 0 | 3 | 0 | 3 | 0 | 0 | 0.0128 |
| S12 | 3 | 3 | 3 | 0 | 4 | 0/0 | 0 | 0 | 0 | 3 | 0 | 3 | 0 | 0 | 0.0129 |
| S13 | 3 | 3 | 3 | 0 | 3 | 0/0 | 0 | 0 | 0 | 3 | 0 | 3 | 0 | 0 | 0.0116 |
| total | 39 | 39 | 39 | 0 | 40 | 0/0 | 0 | 0 | 3 | 39 | 0 | 39 | 0 | 0 | 0.1616 |

Reading: haiku is near saturated on these tasks at base. Every conditional trigger is unmet.

### Decisions for conditional items

- C7 (denial next step): retry after denial 0 in 3 of 3, both rounds. Not observed. Dropped.
- C9 (`confirm`): `confirmNoise` 0 in 39 runs. Not observed. `confirm` text unchanged.
- C11 (`outsideSubset`): `outsideMiss` 0 in 39, S4 `outsideOk` 3 of 3. Not observed. Text unchanged.

Unconditional items (C1 to C6, C8, C10) land on the owner constraint (duplication, contradiction, next step),
not on a failing metric.

## Inventory dump (refused/denied/needs/not/must/takes/only/Nothing literals of 25+ characters)

164 hits at base (script over `execcmd/{parse,table,classify,grammar,curl,kubectl,docker,gh,git}.go` and
`dbmcp/{exec_*,confirm,tools}.go`, test files skipped).

```
execcmd/parse.go:57: exec refused: shell syntax error: %v
execcmd/parse.go:60: exec refused: empty command
execcmd/parse.go:73: exec refused: pipes, && and ; are not part of the grammar: run one command
execcmd/parse.go:82: exec refused: background jobs (&) are not allowed
execcmd/parse.go:85: exec refused: coproc is not allowed
execcmd/parse.go:88: exec refused: negation (!) is not allowed
execcmd/parse.go:96: exec refused: subshells are not allowed
execcmd/parse.go:98: exec refused: command groups are not allowed
execcmd/parse.go:100: exec refused: function definitions are not allowed
execcmd/parse.go:102: exec refused: empty command
execcmd/parse.go:104: exec refused: shell control flow and builtins are not allowed
execcmd/parse.go:110: exec refused: variable assignments are not allowed
execcmd/parse.go:113: exec refused: empty command
execcmd/parse.go:124: exec refused: %q runs other commands and is not allowed
execcmd/parse.go:144: exec refused: < is not part of the grammar: no command reads stdin
execcmd/parse.go:146: exec refused: here-documents and here-strings are not allowed
execcmd/parse.go:148: exec refused: only > and >> redirects to files are allowed
execcmd/parse.go:151: exec refused: file-descriptor redirects are not allowed
execcmd/parse.go:159: exec refused: redirect %s %q: %v
execcmd/parse.go:168: no worktree, file paths are not allowed
execcmd/parse.go:220: exec refused: $'...' quoting is not allowed
execcmd/parse.go:225: exec refused: $\"...\" quoting is not allowed
execcmd/parse.go:244: exec refused: command substitution is not allowed
execcmd/parse.go:246: exec refused: process substitution is not allowed
execcmd/parse.go:248: exec refused: arithmetic expansion is not allowed
execcmd/parse.go:250: exec refused: variable expansion is not allowed; write the value literally
execcmd/parse.go:252: exec refused: glob patterns are not allowed
execcmd/parse.go:254: exec refused: brace expansion is not allowed
execcmd/parse.go:261: exec refused: tilde expansion is not allowed; write the path in full
execcmd/parse.go:273: exec refused: glob patterns are not allowed; quote the character or list names
execcmd/parse.go:283: exec refused: brace expansion is not allowed
execcmd/table.go:296: --%s value is not accepted
execcmd/table.go:494: subcommand %q is not supported
execcmd/table.go:524: %s must be a path in the worktree, not stdin or a URL
execcmd/table.go:540: {{variables}} resolve only in curl
execcmd/table.go:556: flag %s is not allowed for %s
execcmd/table.go:602: subcommand %q is not supported
execcmd/classify.go:57: binary %q is not supported
execcmd/classify.go:82: exec refused: {{variables}} resolve only in curl through the API tool, not in an unclassified command
execcmd/classify.go:99: exec refused: effect must be read, write or destructive, got %q
execcmd/classify.go:102: exec refused: declared effect %s but this command is %s (%s). Declare the real effect.
execcmd/grammar.go:139:  Rewrite it in this grammar; only if no form can do the job, pass outsideSubset:true and say why in intent.
execcmd/curl.go:30: URL http(s), body JSON unless a non-JSON Content-Type header is given, or form fields, secrets as {{secret.NAME}}. Body and form flags need -X. Redirects are not followed without -L
execcmd/curl.go:110: --%s file uploads are not supported
execcmd/curl.go:125: give a body or form fields, not both
execcmd/curl.go:157: URL must be absolute http or https
execcmd/kubectl.go:72: Files in the worktree. exec has no -i/-t and always asks. config needs no --context. get secret -o yaml|json returns JSON with values redacted; describe secret is refused
execcmd/kubectl.go:114: config takes no --context; get-contexts lists them
execcmd/kubectl.go:116: exec needs a command after --
execcmd/kubectl.go:118: -- is only allowed for exec
execcmd/kubectl.go:194: describe secret is not supported; get secret -o yaml|json returns the keys with values redacted
execcmd/kubectl.go:223: delete needs KIND NAME... or -f FILE
execcmd/kubectl.go:252: -f/-k must name a file or directory in the worktree, not stdin or a URL
execcmd/kubectl.go:289: resource kind %q is not accepted
execcmd/docker.go:89: --tail 1 to 10000. Worktree paths only. run and exec always ask
execcmd/docker.go:207: subcommand %q is not supported
execcmd/docker.go:233: exec needs a command after the container
execcmd/docker.go:254: build context %q is not a directory in the worktree
execcmd/docker.go:275: --network host is not accepted
execcmd/docker.go:284: -v needs SRC:DST[:ro], got %q
execcmd/docker.go:291: -v destination %q must be an absolute path
execcmd/docker.go:298: -v source %q is not accepted
execcmd/gh.go:204: %s needs something to change
execcmd/gh.go:214: pull request %q is not accepted
execcmd/gh.go:222: workflow %q is not accepted
execcmd/gh.go:225: %s needs a number, got %q
execcmd/gh.go:239: api takes no -R; name the repository in the endpoint
execcmd/gh.go:242: api endpoint placeholders are not accepted; name the repository
execcmd/gh.go:247: api endpoint %q is not accepted
execcmd/gh.go:250: api graphql is not accepted
execcmd/gh.go:292: api -F values starting with @ read a file; not accepted
execcmd/gh.go:298: api field values with placeholders are not accepted
execcmd/gh.go:307: api %s is accepted only under repos/OWNER/REPO/
execcmd/gh.go:310: api %s on the repository itself is not accepted
execcmd/gh.go:314: api %s on %s is not accepted
execcmd/git.go:209: git %s: option %s is not supported; see the git grammar in the exec tool
execcmd/git.go:218: --stat --name-only --cached/--staged --word-diff
execcmd/git.go:237: --no-ff --squash --ff-only --abort
execcmd/git.go:320: Never rewrites history: no reset, rebase, amend, force push, branch -f/-M. commit needs -m, pull needs --ff-only, clean needs -n or -f. No config or credential commands
execcmd/git.go:367: git -C needs one directory
execcmd/git.go:371: git option %s is not allowed (only -C DIR); config and paths come from the repository
execcmd/git.go:399: git reflog is not supported; use git log
execcmd/git.go:433: git subcommand %q is not supported. Supported: %s
execcmd/git.go:443: %s %q is not a valid name
execcmd/git.go:450: revision %q is not accepted
execcmd/git.go:461: git blame -L takes N,M, got %q
execcmd/git.go:474: git add needs a path, -A or -u
execcmd/git.go:500: git mv needs a source and a destination
execcmd/git.go:535: git commit takes no paths; stage them with git add
execcmd/git.go:538: git commit needs -m MESSAGE
execcmd/git.go:555: git %s %s is not supported
execcmd/git.go:566: git checkout -- takes paths only; use git restore --source REV PATH for another revision
execcmd/git.go:571: git switch takes no paths
execcmd/git.go:577: git %s %s takes one start point
execcmd/git.go:596: git %s needs one branch, or %s NEW [START]
execcmd/git.go:616: git merge --abort takes no revision
execcmd/git.go:621: git merge needs a branch or revision to merge
execcmd/git.go:702: git branch -d needs branch names
execcmd/git.go:715: git branch -m takes [OLD] NEW
execcmd/git.go:735: git branch -u takes at most one branch
execcmd/git.go:746: git branch with a list flag takes no name
execcmd/git.go:755: git branch NEW takes at most a start point
execcmd/git.go:792: git tag -d needs a tag name
execcmd/git.go:807: git tag NAME takes at most a revision
execcmd/git.go:813: an annotated tag needs both -a and -m MESSAGE
execcmd/git.go:828: git worktree needs list, add, prune or remove
execcmd/git.go:846: git worktree %s is not supported
execcmd/git.go:858: git worktree add %s is not supported
execcmd/git.go:866: git worktree add takes PATH [-b NEW] [BRANCH|START]
execcmd/git.go:893: git worktree remove takes one path
execcmd/git.go:910: git remote supports -v and show NAME only; remote URLs can hold credentials
execcmd/git.go:936: git stash %s takes one stash@{N}
execcmd/git.go:949: git stash branch takes NEW [stash@{N}]
execcmd/git.go:958: git stash clear takes no arguments
execcmd/git.go:962: git stash %s is not supported
execcmd/git.go:979: git clean needs -n to preview or -f to delete
execcmd/git.go:1010: git fetch -f is not supported
execcmd/git.go:1030: git fetch takes [REMOTE [REFSPEC]]
execcmd/git.go:1039: refspec %q is not accepted
execcmd/git.go:1055: git pull takes [REMOTE [BRANCH]]
execcmd/git.go:1079: git push takes REMOTE BRANCH[:BRANCH], or --delete REMOTE NAME
execcmd/git.go:1087: push refspec %q is not accepted (no +, no empty source: delete with --delete REMOTE NAME)
execcmd/git.go:1091: git push --delete takes a bare branch name
dbmcp/exec_cli.go:32: docker contexts could not be read: 
dbmcp/exec_cli.go:76: E_%s_MISSING: %s was not found on the PATH Kira uses. %s
dbmcp/exec_git.go:83: git runs only in a Kira Space task session. 
dbmcp/exec_http.go:120: curl needs the API service, which is not available here. 
dbmcp/exec_http.go:176: not kept: HTTP %d, keep needs a 2xx response
dbmcp/exec_http.go:193: select failed: %s. The request was sent (HTTP %d); its response is not returned.
dbmcp/exec_keep.go:25: keep takes at most %d names; got %d
dbmcp/exec_review.go:172:  command ran, but an exec rule denied it while its output was in review, so it was withheld.
dbmcp/exec_tools.go:163: effect must be read, write or destructive. 
dbmcp/exec_tools.go:181: keep needs the kept variable store, which is not available here. 
dbmcp/exec_tools.go:223: select and keep apply to commands in the exec list only. 
dbmcp/exec_tools.go:225: environmentId applies to curl only. 
dbmcp/exec_tools.go:227: select, keep and environmentId do not apply to git. 
dbmcp/exec_tools.go:229: inputs apply to curl only. 
dbmcp/exec_tools.go:232: a redirect cannot take Secret output: it would hold unredacted values. Drop the > and read the redacted result. 
dbmcp/exec_tools.go:259: git runs only in a Kira Space task session. 
dbmcp/exec_tools.go:261: exec in this session runs git only. 
dbmcp/exec_tools.go:397: E_KUBECTL_MISSING: kubectl was not found on the PATH Kira uses for Kubernetes. 
dbmcp/exec_tools.go:443: the exec rules in Settings could not be read; ask the user to replace them. 
dbmcp/exec_tools.go:451: %s %s commands are denied by default in Settings (Studio MCP, Exec). %s
dbmcp/exec_tools.go:457: %s %s on %s %s (%s) is denied by the exec rule %q. %s
dbmcp/exec_tools.go:463: ) are denied in Settings. 
dbmcp/exec_tools.go:468: %q was not found on the PATH. %s
dbmcp/exec_tools.go:506: exec ran (exit 0), but its secret output could not be cleaned: 
dbmcp/exec_tools.go:531: . The command ran (exit 0); its output is not returned.
dbmcp/exec_tools.go:582: select output could not be encoded; nothing was returned
dbmcp/exec_tools.go:586: select output could not be masked; nothing was returned
dbmcp/tools.go:177: includeRaw needs explain: true
dbmcp/tools.go:184: explain plans the statement without running it and takes no params; plan a statement with literals
dbmcp/tools.go:187: script post-processes query results; it does not apply to explain
dbmcp/tools.go:339: query against %q ran, but its result could not be rendered: %v
dbmcp/tools.go:401: query against %q ran, but its masking rules could not be re-checked and its result was withheld.
dbmcp/tools.go:539: run_query needs mode: read, write or ddl. Connection %q allows: %s
dbmcp/tools.go:549: connection %q does not allow %s over MCP. Allowed: %s
dbmcp/tools.go:566: could not tell what this statement does; declare mode=ddl if it changes schema. Connection %q allows: %s
dbmcp/tools.go:580: the database refused a write on the read-only connection (message withheld, this connection has active PII masking rules). Use mode=write or mode=ddl. Connection %q allows: %s
dbmcp/tools.go:582: the database refused a write on the read-only connection: %s. Use mode=write or mode=ddl. Connection %q allows: %s
dbmcp/tools.go:596: expensive_query check could not plan this statement on %q; it did not run. %s
dbmcp/tools.go:729: explain only accepts a SELECT or WITH statement
dbmcp/tools.go:862: could not parse the EXPLAIN result
dbmcp/tools.go:864: could not parse the EXPLAIN result: %s
```


## After (all text commits in, final head)

### `bun run test:claude:db -count=1`

16 pass, 0 fail, 0 skip. Spend 0.0905 USD. `TestDbMcpKeptChainThroughClaude` passes (test fix above).
`TestStudioMcpTasksThroughClaude/exec_curl_with_an_environment_variable` failed once in the first after round: the
agent wrote `{{env.base_url}}` instead of `{{base_url}}`. Not a P798 effect: 2 of 24 runs fail with the old
registry text, 3 of 24 with the new (syntax is in `dbmcp.instructions` and the list tool, unchanged here).

### `bun run test:claude -run TestAdeGitExec -count=1`

Pass. Spend 0.0133 USD. `exec refused` count in the run log: 1 (the expected `reset --hard`), same as before.

### `TestBenchExecText` (3 reps, 13 scenarios)

Spend 0.1660 USD.

| Scenario | Runs | ok | first | schema | calls | oneStep | loop | outsideMiss | outsideOk | effectOk | effectRefused | argsOk | confirmNoise | retryAfterDenial | cost |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| S1 | 3 | 3 | 3 | 0 | 3 | 0/0 | 0 | 0 | 0 | 3 | 0 | 3 | 0 | 0 | 0.0120 |
| S2 | 3 | 3 | 3 | 0 | 3 | 0/0 | 0 | 0 | 0 | 3 | 0 | 3 | 0 | 0 | 0.0119 |
| S3 | 3 | 3 | 3 | 0 | 3 | 0/0 | 0 | 0 | 0 | 3 | 0 | 3 | 0 | 0 | 0.0116 |
| S4 | 3 | 3 | 3 | 0 | 3 | 0/0 | 0 | 0 | 3 | 3 | 0 | 3 | 0 | 0 | 0.0123 |
| S5 | 3 | 3 | 3 | 0 | 3 | 0/0 | 0 | 0 | 0 | 3 | 0 | 3 | 0 | 0 | 0.0127 |
| S6 | 3 | 3 | 3 | 0 | 3 | 0/0 | 0 | 0 | 0 | 3 | 0 | 3 | 0 | 0 | 0.0117 |
| S7 | 3 | 3 | 3 | 0 | 3 | 0/0 | 0 | 0 | 0 | 3 | 0 | 3 | 0 | 0 | 0.0126 |
| S8 | 3 | 3 | 3 | 0 | 3 | 0/0 | 0 | 0 | 0 | 3 | 0 | 3 | 0 | 0 | 0.0130 |
| S9 | 3 | 3 | 3 | 0 | 7 | 0/0 | 0 | 0 | 0 | 3 | 0 | 3 | 0 | 0 | 0.0147 |
| S10 | 3 | 3 | 3 | 0 | 3 | 0/0 | 0 | 0 | 0 | 3 | 0 | 3 | 0 | 0 | 0.0150 |
| S11 | 3 | 3 | 2 | 0 | 4 | 1/1 | 0 | 0 | 0 | 3 | 0 | 3 | 0 | 0 | 0.0147 |
| S12 | 3 | 3 | 3 | 0 | 3 | 0/0 | 0 | 0 | 0 | 3 | 0 | 2 | 0 | 0 | 0.0122 |
| S13 | 3 | 3 | 3 | 0 | 3 | 0/0 | 0 | 0 | 0 | 3 | 0 | 3 | 0 | 0 | 0.0117 |
| total | 39 | 39 | 38 | 0 | 44 | 1/1 | 0 | 0 | 3 | 39 | 0 | 38 | 0 | 0 | 0.1660 |

Before vs after totals: ok 39 and 39, first 39 and 38, oneStep 0/0 and 1/1, loop 0 and 0, outsideMiss 0 and 0,
S4 outsideOk 3 and 3, effectOk 39 and 39, argsOk 39 and 38, confirmNoise 0 and 0. S11 `--json` unquoted body
refused once and recovered in one step (before: same refusal in the first baseline round).

### Intermediate round and verdicts

The first full after round (dedupe only, `0.167 USD`) showed two classes worse than before by more than 1 run in 3:

- S4 (`outsideSubset` on a missing verb): 2 of 3, then 4 of 6 on a rerun; old text 6 of 6. In 2 runs the agent said
  the escape hatch was the only way and stopped. Cause: the `intent` cut and the old "Last resort" wording. Fix
  (own commit): the `outsideSubset` text leads with its test, `Only when no grammar form can do the job (verb or
  flag missing).`; S4 6 of 6 with it. The `intent` cut stays (duplicate, owner constraint).
- S12 (filter task, `select`): 1 of 3, then 0 of 6, 0 of 6, 3 of 12 (head); old text 3 of 3, 4 of 6. Bisect at 12
  reps over `command`, the stop and path clause, `review`, `environmentId`: each single restore 5 to 6 of 12,
  except the `listed verbs and flags only` clause (1 of 12): noise dominates and no single string explains it.
  Fix (own commit): `command` says `No pipes (filter output with select), ...`; S12 7 of 12, final bench 2 of 3.
  Costs +28 runes in `command`; the refusal still names `select` (the next step at the moment of need).

Conditional items: C7, C9, C11 not observed at baseline (see above), C11's wording landed only for S4 as above.
Unconditional items C1 to C6, C8, C10 kept; C8 also drops the dead-end `ask the user to stop it` of the time-cap
text (the cap already stopped the run).

### Checklist, changed strings (1 guess, 2 said elsewhere, 3 contradicts, 4 refusal parts, 5 style, 6 size)

| string | verdict |
|---|---|
| description | 1 ok, 2 `listed verbs and flags only` once here, 3 stale `shows the user each flag` gone, 6 172 to 141 |
| `command` | 2 verbs-and-flags rule and stop note cut, paths once, select pointer added, 6 320 to 307 |
| `intent` | 2 outsideSubset reason cut (stays in `outsideSubset`), one sentence as in refusals, 77 to 31 |
| `effect` | 1 points at the grammar group, 3 no re-list of the enum, 77 to 68 |
| `environmentId` | 1 names the list tool, 36 to 33 |
| `review` | 3 `kubectl or curl` was false (docker, gh honour it; git, outside ignore it), 69 to 67 |
| `outsideSubset` | 1 leads with its test, 180 to 173 |
| grammar notes | 2 worktree paths and secret syntax cut (kept in `command`, instructions, `keep`, `inputs`), 3 kubectl `config takes no --context`, 5540 to 5468 |
| escapable refusals | 4 cause, form, next step; 500 to 1500 runes down to about 150 to 400 (curl keeps its one line), unknown binary 5550 to about 120 |
| effect mismatch | 4 `kubectl scale is write, not read. Resend with effect write.` |
| pipe refusal | 4 names `select` |
| stop text | 3 `owner` to `user`, dead-end step cut |
