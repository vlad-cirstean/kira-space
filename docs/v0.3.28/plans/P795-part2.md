# P795 Part 2: exec card order and dedupe

Base: `9920adc16` (chapter/v0.3.28, P795 Part 1 landed). Spec row: `SPEC.md` P795 Part 2. One sequential Sonnet
implementer.

Owner feedback 2026-12-02 on the P795 cards: close, but inconsistent. (1) Target first (URL, image, PR, resource),
then the main command, then flags by importance, not argv order (docker volumes are minor, never first). (2) No
redundancy: an Options pill repeated as a note line, two lines for one `--force`, notes repeating the label. (3) The
outside-subset command is one plain line; it gets the formatted, highlighted raw view.

## Today (verified in this worktree; codegraph index is the main checkout, spots confirmed by Read)

- Order: `fieldBuilder.fields()` (`fields.go` 327) sorts by bucket only (action, positional, target, behaviour, output,
  tail, redirect), argv order inside a bucket. Bucket from `Flag.Role` (`target|behaviour|output`, empty is
  behaviour; `table.go` 590) or `gitRoles` (`notes.go`, 6 canons). `Role` has no other reader (`grep Role
  internal/execcmd`): it exists only for card order. `withRedirects` (`view.go` 786) appends redirect fields last.
- Wire: `Field.Group` is the bucket name; `packages/shared/domain/dbmcp.ts` (562) line 343 enums it.
- Frontend `ExecFields.vue` (181): headline (action + `subject`), rows (fields with parts) in wire order, then one
  Options row of every valueless field, then each pill's note again as `Label · note` (lines 159-176). Row notes
  collect under all values (lines 122-137), not beside the value they explain. `hints()` dedupes equal notes.
- `ExecValue.vue` (173) mount: arrow, a lock/unlock icon and a separate `ro` Badge.
- Outside: `execcmd.Outside(s, raw)` (`classify.go` 98) returns `Plan{Raw, Notes}`; no argv kept. `execItemParts`
  (`dbmcp/exec_approval.go` 186) sends `raw`, `notes`, `stage: null`. `ExecBody.vue` (129) shows `ApprovalCode` of
  `payload.raw`. Outside argv is always literal: `Parse` (mvdan.cc/sh) refuses every expansion with an unescapable
  refusal (`parse.go`), and `outside()` spawns `r.cmd.Argv`. So the argv is already mvdan's word-part reduction.
- Approval items live in memory (no payload column in storage): a wire enum change needs no migration.

## Audit of the 16 crops (rendered at base, `--workers=1`, all viewed)

Order (argv or bucket order, not importance):

- docker-run, docker-run-raw: `run alpine`, then Mounts, Ports, Environment, Command, Options. Mounts first;
  the inner command (`ls /data`, the main command) sits fourth.
- kubectl-write, kubectl-write-raw: `scale deployment orders-api`, Namespace, Replicas: right by luck (target bucket
  before behaviour). `kubectl get -o wide -A -l` would put the `-A` warn pill last in Options, below Output.
- gh-merge, gh-merge-raw: `pr merge #12`, Merge method, Options: fine order; danger pill lands in the trailing
  Options row, below every valued row on bigger cards.
- docker-rm-force: `rm web`, Options Force: the only danger flag sits in the generic trailing row.
- git-remove, git-remove-raw: `worktree remove <path>`, Directory: the `-C` directory row.
- curl-read, curl-write, curl-write-raw, select, keep: request line (method, URL) first, body, headers: correct.
  curl fields (`-L`, `--max-time`) would follow in argv order.
- kubectl-read: `get pods`, Namespace: fine.
- kubectl-outside-notes: Command (one plain line), Flag notes: no structure.

Redundancy (one fact shown twice or more):

1. docker-run: pill "Remove on exit", then line "Remove on exit · Container is deleted on exit; its filesystem is
   lost.": label twice, two icons (trash in pill, warning glyph on the line).
2. docker-run: read-only mount: green lock, `ro` Badge and note "Host path mounted read-only.": three elements, one
   fact. Read-write mount: unlock icon and "Host path mounted read-write: ..." (two). Both notes sit under the second
   mount, not beside the value each explains.
3. gh-merge: pill "Delete branch", then "Delete branch · Deletes the head branch after the merge.": label twice.
4. docker-rm-force: pill "Force", then "Force · Removes running containers ...": label twice. Same for git
   `worktree remove --force` (owner's "two rows about `--force`") and `clean -f`.
5. git-remove: Directory row `/home/test/work/api` repeats the header location (`api git /home/test/work/api`): the
   `-C` dir is the folder `PlanGit` resolves (`GitPlan.Dir`, the header `Location`).
6. Note text that repeats its label or value (`notes.go`): dry-run "Dry run: nothing is changed."; no-ff (label
   "Merge commit") "Always creates a merge commit."; method DELETE "Sends a DELETE." (the chip says DELETE); curl `-L`
   (label "Follow redirects") "Follows redirects; ..."; `d` (label "Directories") "Also deletes untracked
   directories."; gh `--yes` (label "Skip prompt") "Skips gh's own prompt."; push `--set-upstream` "Sets the
   upstream ...".
7. Noted, not changed: curl header strip shows the host twice in the story (`api.acme.example api.acme.example`: story
   data, env name equals host; header stays per spec). Icon repeats (merge method and action both `git-merge`;
   replicas and deployment both `layers`) are glyph choices, not repeated facts.

## Decisions

### D1: one importance model, in Go tables

`Role` is renamed `Rank` (it had no reader but card order). `type Rank string` in `table.go`, bands in card order:

| Rank | Group on wire | What | Examples |
| --- | --- | --- | --- |
| (action) | `action` | verb words | `scale`, `pr merge` |
| `RankSubject` | `subject` | positionals: what it acts on | image, container, kind/name, resource, PR, path, endpoint, `--` paths |
| `RankTarget` | `target` | flags selecting or scoping the target | namespace, selector, container `-c`, all namespaces, filters, state, author, base, ref, host |
| `RankInput` | `input` | main action input | inner command, replicas, file, message, title, body, merge method, review, method, fields, tags, name |
| `RankEffect` | `effect` | changes outcome or risk: destroys, skips a check, acts later unasked, dry run | force, delete, delete branch, remove volumes, auto-merge, skip prompt, dry run |
| `RankEnv` | `environment` | networking and environment | ports, env, network, user, workdir, platform, build args, time limit |
| `RankStorage` | `storage` | storage and mounts | mounts, redirect files |
| `RankOutput` | `output` | output and display | output, format, tail, since, limit, json, timestamps, paginate |
| `RankMisc` | `misc` | minor options | remove on exit, detached, pull, no cache, draft, follow redirects |

Sort key in `fields()`, all from tables, never argv order:

1. band (above order);
2. valued fields before valueless ones (so a band's pills are contiguous at its end);
3. table order: positional index (subject), inner command before flags (input), index in `Renderer.Flags` (table
   flags), index of the canon in the verb's `gitFlags.groups` (git), appearance (redirects).

Error promotion: a field ranked after `effect` with any value of tone `error` sorts in the `effect` band (docker prune
`-a`, gh `-X DELETE`). Danger flags thus sit visible, high (right after input), once. `input` stays (replicas 0).

`Flag.Rank` is set on every table flag whose field is not `FieldNone` (no default). git: `gitRanks map[string]Rank` in
`notes.go` replaces `gitRoles`, keyed like `gitFieldIDs` (`verb:canon` override, then canon), covering every canon of
`gitVerbFlags`. Guard: `TestFieldLabels` extends to "every emitted field id has a label and a rank" (same loop over
tables; no new test function).

Why bands, not numeric ranks per flag: one fixed rank per kind across every binary (spec), readable in table review,
and the frontend needs the band name anyway (pill row label). Within a band, table order is the importance order:
reorder table entries where needed (below). Grammar reads `Verb.Flags` lists and, for curl only, `Renderer.Flags`
order: do not reorder curl's table; `TestGrammarBudget` and `budget.tsv` stay unchanged.

Wire: `Field.Group` carries the band name (enum above replaces the bucket names). No rank number on the wire: the
frontend renders in wire order and never sorts.

### D2: per-binary ranks and resulting order

kubectl (`kubectl.go`): namespace, selector, all-namespaces, container `target`; replicas, to-revision, filename,
kustomize `input`; dry-run `effect`; output, show-labels, containers, tail, since, previous `output`. Positionals
`subject`; exec command `input`.

- get/describe: `get [pods] web-1` · Namespace, Selector · Scope [All namespaces] + hint · Output wide · Display [Show labels].
- logs: `logs web-1` · Container · Last lines, Since · Display [Previous container].
- top: `top [pod]` · Namespace, Selector · Scope [All namespaces] · Display [Per container].
- rollout status/history/restart/pause/resume: `rollout restart [deployment] x` · Namespace. undo: + To revision.
- apply: `apply` · Namespace · File or Kustomization · Dry run `server` + hint.
- scale: `scale [deployment] orders-api` · Namespace · Replicas (error tone at 0) · Dry run.
- delete: `delete [pod] web-1` · Namespace · File · Dry run.
- exec: `exec web-1` · Namespace, Container · Command.

docker (`docker.go`): filter, type, all `target`; name, tag(s), file (dockerfile), target (buildTarget) `input`;
force, volumes (removeVolumes) `effect`; publish, env, network, workdir, user, platform, build-arg `environment`;
volume (mounts) `storage`; format, last, tail, timestamps, since, no-stream `output`; rm (autoRemove), detach, pull,
no-cache `misc`. Inner command `input`. Move `build-arg` after `platform` is already true (51 before 55).

- run: `run alpine` · Command `ls /data`, Name · Ports, Environment, Network, Working directory, User, Platform ·
  Mounts · Pull · Options [Remove on exit] + hint, [Detached]. (Owner: image and command, ports and env, then mounts
  and minor options last.)
- exec: `exec web` · Command · Environment, Working directory, User.
- rm: `rm web` · Effects [Force] + hint, [Remove volumes] + hint. rmi: `rmi alpine` · Effects [Force].
- logs: `logs web` · Last lines, Since · Display [Timestamps].
- build: `build .` · Tags, Dockerfile, Build target · Platform, Build args · Options [No cache].
- ps/images: Filter · Scope [All] · Last, Format. stats: Display [Single snapshot].
- system/image/volume/network prune: Effects [Force], [All] (error tone promotes it), [Remove volumes].

gh (`gh.go`): state, author, assignee, base, head, label (labels), job, branch, workflow, status, failed
(failedOnly), ref, hostname (host) `target`; title, body, body-file, reviewer, add-label, remove-label, add-reviewer,
approve/comment/request-changes (review), merge/squash/rebase (mergeMethod), method, raw-field/field (fields)
`input`; delete-branch, auto (autoMerge), yes (skipPrompt) `effect`; limit, json, comments, name-only, log,
log-failed, paginate `output`; draft `misc`. Table move: `method` before `raw-field` (api: method then fields).

- pr merge: `pr merge #12` · Merge method `squash` + hint · Effects [Delete branch] + hint, [Auto-merge] + hint.
- pr/issue view: `pr view #12` · JSON fields · Display [Comments].
- pr list / issue list / run list: `pr list` · State, Author, Assignee, Base, Head, Labels · Limit, JSON fields.
- pr create / issue create: `pr create` · Base, Head, Labels · Title, Body, Reviewers · Options [Draft].
- pr/issue edit, comment, close, reopen, ready, review: `pr review #12` · Review `approve`, Body.
- run view/rerun/cancel: `run view 42` · Job · Scope [Failed jobs only] · Display [Log], [Failed log].
- workflow run: `workflow run ci` · Ref · Fields. repo view, release list/view: output only.
- api: `api repos/acme/api/issues` · Host · Method `POST`, Fields · Display [All pages] + hint. `-X DELETE`: method
  value tone error, row stays in `input` (before effect: highest after target).
- issue delete: `issue delete #7` · Effects [Skip prompt] + hint.

git (`git.go`, `notes.go` `gitRanks`): `dir` becomes `Field: FieldNone` (D3 R5). Ranks by canon:

- `target`: all (add, branch, commit, fetch), update, remotes, no-merged, contains, merged, first-parent, since,
  author, grep, cached/staged (diff), modified, others, exclude-standard, r/recursive, tags, L (lines),
  include-untracked, `--` paths stay `subject`.
- `input`: message, e (pattern), source, create/b (newBranch), move, set-upstream-to, unset-upstream, list, abort,
  continue, no-ff, squash, ff-only.
- `effect`: force, D (forceDelete), delete, x (ignored), d (directories), dry-run.
- `output`: short, branch (branchInfo), porcelain, stat, name-only, word-diff, unified, oneline, patch, graph,
  max-count, format, line-number, files-with-matches, abbrev-ref, show-toplevel, count, summary, numbered, verbose,
  show-current.
- `misc`: ignore-case, word-regexp, always, annotate, no-edit, prune, set-upstream, `rm:cached`.

Examples: `worktree remove <path>` · Effects [Force] + hint. `clean` · Effects [Force], [Ignored files],
[Directories] + hints. `commit` · Scope [All] · Message. `branch -D x` · Effects [Force delete]. `push origin x` ·
Effects [Delete] + hint. `log` · Author, Since · Max count, Format · Display [One line].

curl (`curl.go`, no table reorder): location (followRedirects) `misc`; max-time `environment`; max-filesize
`output`. Request box first (method, URL, body, headers), then Time limit, Size limit, Options [Follow redirects] + hint.

Redirects (`writesTo`, `appendsTo`) `storage`; `withRedirects` inserts by rank (stable sort after append), not last.
`args` (git remote) `subject`.

### D3: one element per fact

Go rules (the note builder never emits a second element):

- R1: a note lives only on a `FieldValue`. A valueless field's note is its pill hint; nothing else (no fact, no
  outside note) repeats it.
- R2: `fieldBuilder.add` blanks a value's `Note` (keeps `Tone`) when an earlier value of the same field has the same
  note text. Moves the frontend `hints()` dedupe to Go: the wire carries each note once.
- R3: a note's text never contains its field's label (case-insensitive) and never restates the value. Guard:
  `TestNotesNameFlags` checks each renderer note against `fieldLabel` of its flag's field id; a note with empty
  `Text` must have a `Tone`.
- R4: a fact the value's shape already draws carries tone only. Read-only mount: `{Long: "volume", Value:
  rx(`:ro$`), Tone: ToneOK}` without text; `-X DELETE`: tone error without text.
- R5: a fact the header shows is `FieldNone`: docker/kubectl `--context`, gh `-R` (already), git `-C` (new). Drop the
  `directory` label if nothing else emits it.

Note texts (`notes.go`), rewritten per R3:

- kubectl dry-run: "Nothing is changed."
- docker rm: "Its filesystem is lost when it stops." volume (read-write): "The container can change these host files."
- docker volume `:ro`: no text (R4). curl location: "Each hop is checked against the rules."
- gh delete-branch: "Removes the head branch once merged." gh yes: "This approval is the only check." gh method
  DELETE: no text (R4).
- git no-ff: "Even when a fast-forward is possible." d (clean): "Also deletes untracked folders." push delete: "Removes
  the branch on the remote." set-upstream: "The local branch tracks the pushed one."

Others stay. Outside notes are not field notes (no label): unchanged.

Frontend (one element per fact):

- Pill block: consecutive valueless fields of one group form one `ApprovalDetailItem` labelled by band:
  `target` "Scope", `effect` "Effects", `environment` "Runtime", `storage` "Storage", `output` "Display", `misc`
  "Options" (existing key). A pill with a note renders as one line: `Badge` (icon, label, tone variant) then the hint
  text in its tone colour, no glyph, no label (`flex flex-wrap items-baseline gap-x-2`). Note-less pills of the block
  pack on one line after those. testids kept: pill `${prefix}-field-${id}`, hint `${prefix}-field-note` with
  `data-tone`.
- Value rows: each value followed by its own hint (glyph and text), so a note sits beside what it explains. `kv`
  values keep the pill flow; their hints (once, R2) follow the flow.
- Mount: one `Badge` (variant `ok` for `ro`, `warn` otherwise) with the lock/unlock icon and the mode word (`ro`, or
  `rw` when implicit). The separate lock icon goes. Row icon tone follows the worst value tone (unchanged).
- Delete the `hints()` dedupe filter (R2 does it) and the `Label ·` prefix.

### D4: card layout in wire order

`ExecFields.vue`: headline = `action` and `subject` fields (unchanged: icon, verb, target chips). Then blocks in wire
order: a valued field is a row; consecutive valueless fields of one group are one pill block (D3). No `.sort`, no
`filter` that reorders: `blocks` is one pass over `fields`. Every field element (headline span, row, pill) gets
`data-field="${id}"` so specs read DOM order.

Headline stays verb then target on one line ("run alpine", "scale deployment orders-api"): the target is the first
content and the largest chips; the verb alone would not say what the card is. Q1.

### D5: outside-subset command: same formatted, highlighted view

Go, new `execcmd/outside.go` (move `OutsideNotes`, `noteHits`, `verbPresent` there from `view.go`):

- `OutsideView(c Cmd) View`: walks `c.Argv` (literal, from mvdan) with the same `builder` and `markWraps`:
  - element 0 `KindBin`, `elemBin`;
  - registered binary (`Lookup`): the first non-flag word that is in some `Verb.Names`, then the next word if in that
    verb's `Subs`: `KindVerb`, `elemVerb` (a global flag and its value before it stay on the head line, as today);
  - `--`: `KindSep`, `elemOther`; every word after it `KindCmd`, `elemOther`;
  - `--long=value`: flag token, `=` sep, value token, `elemFlag`; `-x`, `--long`: `KindFlag`, `elemFlag`;
  - a non-flag word right after a flag element: `elemValue`, `KindValue`, unless the binary's table knows the flag
    as boolean (`Meta == ""`), then `elemOther`, `KindArg`; an unknown flag's next word counts as its value (display
    only: it stays on the flag's line);
  - other words `KindArg`, `elemOther`; all-digit value or arg `KindNumber` (`numberize`).
  - `Raw` is the shell-quoted argv; then `withRedirects` (redirect tokens and wraps; fields stay empty).
- `Outside(s, raw)` sets `Plan.View *View json:"view,omitempty"` for its one command. `Plan.Raw` stays the verbatim
  agent text: the approval statement, the rule text, the audit and the copy button use it, never the view.
- `execPayload.View *execcmd.View json:"view"`: outside only (null otherwise), from `Plan.View`.

Display may quote differently from the agent text (`"a b"` shows as `'a b'`): the view shows what runs (the argv
`outside()` spawns); copy copies the verbatim `payload.raw`. No masking change: today's card already shows `raw`
verbatim.

Frontend: new `ExecRawLines.vue` (the inner body of `ExecRawCommand`: `rawLines`, hanging indent, ` \`,
`CopyIconButton`), props `tokens`, `copyText`, `prefix`. `ExecRawCommand` wraps it in the collapsible (copies
`view.raw`). `ExecBody` outside branch: Command row shows `ExecRawLines` open (`copyText = payload.raw`) when
`payload.view`, else `ApprovalCode` as today. testids `exec-approval-raw` (row), `exec-approval-raw-line`,
`exec-approval-raw-copy`. Flag notes row unchanged.

Unit test `TestOutsideView` (`view_test.go`, table, earns it: verb detection, `=` split, value after a known bool vs
unknown flag, `--`, redirects interact): `kubectl delete pod web-1 --grace-period=0 --force --context x`, `docker
--context c run --privileged -v /a:/b alpine sh`, `git push --force origin main`, `terraform apply -auto-approve`
(unregistered: no verb kinds, `-auto-approve` flag line), `kubectl exec web -it -- sh -c 'ls /'`, a `>` redirect.

### D6: what goes, what stays

Goes: `Role`, `RoleTarget|Behaviour|Output`, `roleOf`, `roleBucket`, `gitRoles`, `gitRole`, bucket consts and
`bucketNames`, `hints()` filter and the `Label ·` hint prefix, the standalone mount lock icon, the `directory` field
(git `-C`), the bucket names in the zod enum.

Stays: header strip (context, binary, server), headline, field ids and labels, testids (`-fields`, `-headline`,
`-field-${id}`, `-field-note`, `-field-toggle`, `-options` now only on the misc block, `-raw*`), raw disclosure argv
order and wrap rule, `Result.Title()` (head fields keep positional order), tones, glyph tables.

## Backend

- `table.go` (590): `Rank` type, consts, `rankOrder`; `Flag.Rank` replaces `Role`. ±0.
- `kubectl.go` (417), `docker.go` (301), `gh.go` (318), `curl.go` (160): `Rank:` on every non-`FieldNone` flag
  (replace `Role:`); gh `method` moved before `raw-field`. ~+0 lines (in-line edits).
- `git.go` (1148): `dir` flag `Field: FieldNone`. `notes.go` (85): `gitRanks` (~25 lines) replaces `gitRoles`; note
  texts per D3. +20.
- `fields.go` (327): `Field.rank`, `Field.order` (unexported); `get(id, rank, order, head)`; `positional` order =
  index, `cmd` order -1, `flag` order = index in `r.Flags`, `gitFlag` order = canon index in the verb's groups;
  `add` R2 blank; `fields()` sort key D1 with error promotion; `Group` = band name. +30.
- `view.go` (786): call sites pass rank and order; `withRedirects` inserts by rank (stable sort); move outside notes
  out. -60.
- `outside.go` (new, ~150): D5 plus moved `OutsideNotes`, `noteHits`, `verbPresent`.
- `classify.go` (98): `Plan.View`; `Outside` sets it. +6.
- `dbmcp/exec_approval.go` (186): `execPayload.View`. +3.
- Tests: `registry_test.go` (227) `TestFieldLabels` adds rank check, `TestNotesNameFlags` adds R3; `view_test.go`
  (482) `TestViewFields` expectations to the new order, `TestOutsideView` new. +70.

## Frontend

- `packages/shared/domain/dbmcp.ts` (562): group enum `['action','subject','target','input','effect',
  'environment','storage','output','misc']`; `execPayloadSchema.view: execViewSchema.nullable().default(null)`;
  comments. +3.
- `studio/approvals/ExecFields.vue` (181 to ~170): D3, D4.
- `ExecValue.vue` (173): mount Badge (D3). -5.
- `ExecRawLines.vue` (new, ~45); `ExecRawCommand.vue` (57 to ~30).
- `ExecBody.vue` (129): outside branch (D5). +6.
- `packages/theme/src/i18n/en.json`: pill block labels `studio.dbMcp.approval.exec.pills.{target,effect,
  environment,storage,output}.label` ("Scope", "Effects", "Runtime", "Storage", "Display"); misc reuses
  `...exec.options.label`. "Scope" and "Effects" already exist (lines 3515, 15682): if the i18n lint refuses duplicate
  text, reuse those keys instead. Pseudo locale is generated.
- Rules: `<script setup lang="ts">`, Tailwind only, `Badge`, `CopyIconButton` (VueUse `useClipboard` stays declined:
  `clipboard.ts` requirement, a rejected write must surface). No store, no fetch.

## Tests (split per CLAUDE.md: same scenarios in Go flow and UI spec)

### Flow (backend half)

Helper in `dbmcpflow/exec_view_test.go` (140) and `adeflow/gitexec_test.go`: `fieldOrder(v) string` (ids joined by
space). Every scenario passes flags in an order unlike the expected card order. Reads use `confirm` to raise a card.
Each writes contract `cardOrder<Name>` (or reuses the existing key).

`exec_cli_test.go` (389):

- `dockerRunMount` (existing argv): `action image command ports env mounts autoRemove`; groups assertion becomes
  `storage/mount environment/kv subject/`; mount 0 has tone ok and no note, mount 1 a note without "read-write".
- `cardOrderDockerExec`: `docker --context colima exec -u app -e A=1 -w /srv web ls /` gives `action container
  command env workdir user`.
- `cardOrderDockerLogs` (confirm): `docker --context colima logs -t --since 5m --tail 50 web` gives `action container
  tail since timestamps`.
- `dockerRmForce` (existing): `action container force`; force note does not contain "Force".
- `ghMerge`: argv `gh pr merge 12 --auto --delete-branch --squash -R acme/api` gives `action pullRequest mergeMethod
  deleteBranch autoMerge` (denied as today: nothing runs).
- `cardOrderGhAPI`: `gh api repos/acme/api/issues --paginate -f title=x -X POST` gives `action endpoint method fields
  paginate`.
- `cardOrderGhList` (confirm): `gh pr list --json number --limit 5 --author @me --state open -R acme/api` gives
  `action state author limit json`.

`exec_test.go` (713):

- `scale` (existing; argv already has `--replicas` before `-n`): `action resource namespace replicas`; raw lines
  unchanged.
- `cardOrderKubectlGet` (confirm): `kubectl get pods --show-labels -o wide -A -l app=web --context kind-dev` gives
  `action kind selector allNamespaces output showLabels`; groups `target` for selector and allNamespaces.
- `cardOrderKubectlExec`: `kubectl exec -c app web-1 -n default --context kind-dev -- ls /` gives `action pod
  namespace container command`.
- `cardOrderCurl` (confirm): `curl -L --max-time 5 <http>/echo` gives `maxTime followRedirects`.
- `outsideNotes` (existing): payload `view` raw lines `kubectl delete pod web-1`, `--grace-period=0`, `--force`,
  `--context kind-dev`; payload `raw` equals the command verbatim; notes unchanged.

`adeflow/gitexec_test.go` (345): `worktreeRemove` argv adds `--force` before the path (`git -C <dir> worktree remove
--force <wt>`): fields `action path force`, no `directory` field (line 155 assertion changes); raw line 1 `git -C
<dir> worktree remove`. If `PlanGit` refuses `--force` there, add it as a separate subtest with its own contract and
keep the old one.

Contracts regenerate from `apps/kira-space`: `KIRA_CONTRACT=write go test -p 2 ./internal/flows/dbmcpflow
./internal/flows/adeflow` (plus `KIRA_FLOW_COMPLETE=1 KIRA_FLOW_DOCKER=require` for complete-gated cases). Review the
diff: field order, `group` values, notes, `view` on outside payloads, the new `cardOrder*` keys and the extended
argv; nothing else.

### UI (frontend half), same scenarios

`bun run build:test` first, then only these specs (Playwright `ui`).

- New `studio/approvals-exec-order.spec.ts` (~90): for each contract above (`dockerRunMount`, `cardOrderDockerExec`,
  `cardOrderDockerLogs`, `dockerRmForce`, `ghMerge`, `cardOrderGhAPI`, `cardOrderGhList`, `scale`,
  `cardOrderKubectlGet`, `cardOrderKubectlExec`, `cardOrderCurl`, `worktreeRemove`), seed the item and assert
  `[data-field]` ids in DOM order equal the same literal list as Go. Plus: docker run pill `autoRemove` and its hint
  share one parent line, the hint text does not contain "Remove on exit"; gh merge `exec-approval-field-note` texts
  never contain a pill label; read-only mount has one lock Badge with `ro` and no note; kubectl get pill block label
  "Scope" precedes "Display"; outside card `exec-approval-raw-line` count 4, line 1 `kubectl delete pod web-1`, copy
  writes `payload.raw` (clipboard spy `tests/ui/studio/support/clipboard.ts`).
- Update `studio/approvals-exec.spec.ts` (535), `approvals-exec-cli.spec.ts` (197), `ade-v2-git-exec.spec.ts` (114):
  options/hint assertions (no `Label ·`), outside card raw lines, no Directory row.
- `approvals-alignment.spec.ts` (660): fixture `exec.run:6` groups to the new names.
- `studio/approvals-exec-review.spec.ts`, `e2e-review-request.spec.ts`: run to confirm.
- Visual baselines: PR CI.

### Screenshots (`tests/screenshots/studio/execReview.shot.ts`, 341)

- CARDS `contains`: docker run `Mounts`, docker rm `Effects`, gh merge `Merge method`, git `worktree remove`,
  outside `Unclassified`. Add `exec-review-kubectl-get` (contract `cardOrderKubectlGet`, `contains: 'Scope'`) and
  `exec-review-gh-api` (`cardOrderGhAPI`, `contains: 'Fields'`). The git card now carries `--force` from its contract.
- Run `bun run screenshots -- execReview --workers=1 -g "exec review card"` (run `bash scripts/setup.sh` first in a
  fresh worktree: bindings), convert each `screenshots/crop/exec-review-*.webp` to png and open every one with Read.
  Acceptance, every card, by LOOKING:
  - Target first: headline holds verb and target; no flag row above it; curl request line first.
  - Order per D2: docker run Command before Ports/Environment, Mounts after them, Options last; kubectl get Scope
    before Display; gh merge Merge method before Effects; danger pills right under the input rows.
  - One place per fact: no label text twice on a card (pill label never repeated in its hint), no note under a
    read-only mount, one lock Badge per mount, no Directory row on git, header facts not repeated in rows.
  - Every hint beside the pill or value it explains; mount hints not collected under the last mount.
  - Outside card: multi-line highlighted command (binary bold, verb words, flags coloured, one flag per line, ` \`),
    copy button; Flag notes row below.
  - No clipped text; nothing overflows.
  Fix and reshoot until all pass; commit body names the crops viewed.

## Docs (`docs/ARCHITECTURE.md`)

- Line 1476 (`ExecFields`): blocks in wire order, never sorted; pill blocks per band with inline hints (no label
  repeat); hints beside their value; mount mode Badge; outside card shows `ExecRawLines` of `payload.view`, copy
  copies verbatim `payload.raw`; `ExecRawLines` shared by the disclosure.
- Line 3196 (command view): `Flag.Rank` and `gitRanks` replace `Flag.Role` and `gitRoles`.
- Line 3197 (typed fields): replace the bucket order sentence and `Field.Group` bucket list with the rank bands, sort
  key (band, valued first, table order), error promotion, rules R1 to R5, `TestFieldLabels` rank check;
  `OutsideView`, `Plan.View`, `execPayload.view` (P795 Part 2).
- No process file change.

## File inventory (LoC at base)

Go (`apps/kira-space/internal/`): `execcmd/table.go` 590, `kubectl.go` 417, `docker.go` 301, `gh.go` 318, `curl.go`
160, `git.go` 1148, `notes.go` 85, `fields.go` 327, `view.go` 786, `classify.go` 98, new `outside.go`,
`registry_test.go` 227, `view_test.go` 482; `dbmcp/exec_approval.go` 186; `flows/dbmcpflow/exec_view_test.go` 140,
`exec_test.go` 713, `exec_cli_test.go` 389; `flows/adeflow/gitexec_test.go` 345; contracts
`tests/contract/dbmcp-exec.json`, `dbmcp-exec-cli.json`, `ade-git-exec.json` and every other file carrying `"group"`
(7 today).

Frontend: `packages/shared/domain/dbmcp.ts` 562; `apps/kira-space/frontend/src/studio/approvals/ExecFields.vue` 181,
`ExecValue.vue` 173, `ExecRawCommand.vue` 57, new `ExecRawLines.vue`, `ExecBody.vue` 129;
`packages/theme/src/i18n/en.json`.

Specs (`apps/kira-space/tests/`): new `ui/studio/approvals-exec-order.spec.ts`; `ui/studio/approvals-exec.spec.ts`
535, `approvals-exec-cli.spec.ts` 197, `ui/ade-v2-git-exec.spec.ts` 114, `ui/approvals-alignment.spec.ts` 660,
`screenshots/studio/execReview.shot.ts` 341.

Docs: `docs/ARCHITECTURE.md`.

## Commits (sequential, one implementer)

1. `feat(execcmd): rank bands order the card fields` (Rank, table ranks, gitRanks, git `-C` FieldNone, gh `method`
   move, fields.go sort and promotion, view.go call sites and redirects, `TestFieldLabels` rank check,
   `TestViewFields`).
2. `fix(execcmd): one note per fact` (note texts, ro and DELETE tone only, R2 in `add`, `TestNotesNameFlags` R3).
3. `feat(execcmd): formatted view of an outside-subset command` (`outside.go`, `Plan.View`, `execPayload.View`,
   `TestOutsideView`).
4. `test(flows): card order per binary, regenerate contracts`.
5. `feat(workbench): exec card in wire order, inline pill hints, outside raw lines` (schema, ExecFields, ExecValue,
   ExecRawLines, ExecRawCommand, ExecBody, en.json). Fold spec edits in if typecheck needs them.
6. `test(ui): exec card order and one element per fact`.
7. `test(screenshots): exec review order crops` (body names the crops viewed).
8. `docs: architecture exec card order (P795 Part 2)`.

Each commit passes the pre-commit hook in a normal commit. No `--no-verify` as done.

## Checks

From `apps/kira-space`: `go build ./...`, `go vet ./...`, `golangci-lint run`, `go test ./internal/execcmd/...
./internal/dbmcp/... ./internal/llmprompts/...` (`TestGrammarBudget` green, `git diff --stat` shows nothing under
`internal/llmprompts` and no `budget.tsv` change), `go test -p 2 ./internal/flows/dbmcpflow ./internal/flows/adeflow`
(plus the complete gate).

From repo root: `bash scripts/setup.sh` (bindings) in a fresh worktree, `bun run typecheck`, `bun run lint`, `bun run
lint:dead`, `bun run build:test`, then the touched UI specs, then the screenshot step and the LOOK step. No real
`claude` run: no tool text or Claude integration change.

## Grep gate (`rtk bypass` for raw counts)

Each prints 0:

- `rtk bypass grep -rnE 'RoleTarget|RoleBehaviour|RoleOutput|gitRoles|roleBucket|bucketNames' apps/kira-space/internal | wc -l`
- `rtk bypass grep -n "'behaviour'\|'redirect'\|'tail'" packages/shared/domain/dbmcp.ts | wc -l`
- `rtk bypass grep -n 'f.label }}</span> ·' apps/kira-space/frontend/src/studio/approvals/ExecFields.vue | wc -l`
- `rtk bypass grep -nE '\.sort\(|toSorted|sortBy' apps/kira-space/frontend/src/studio/approvals/ExecFields.vue | wc -l`
- `rtk bypass grep -nE 'mounted read-only|Dry run:|Sends a DELETE|Always creates a merge commit' apps/kira-space/internal/execcmd/notes.go | wc -l`
- `rtk bypass grep -c '"field": "directory"' apps/kira-space/tests/contract/ade-git-exec.json`
- `rtk bypass grep -rn '<style' apps/kira-space/frontend/src/studio/approvals/Exec*.vue | wc -l`
- `rtk bypass grep -rn 'useClipboard' apps/kira-space/frontend/src/studio/approvals | wc -l`

Positive (nonzero): `type Rank` in `table.go`; `RankEffect` in `fields.go`; `gitRanks` in `notes.go`; `OutsideView`
in `classify.go`; `"group": "environment"` and `cardOrderGhAPI` in `tests/contract/dbmcp-exec-cli.json`; `"view"` in
the `outsideNotes` entry of `tests/contract/dbmcp-exec.json`; `data-field` in `ExecFields.vue`; `ExecRawLines` in
`ExecBody.vue` and `ExecRawCommand.vue`; `cardOrder` in `approvals-exec-order.spec.ts`; `TestOutsideView` in
`view_test.go`.

## Ownership

One sequential implementer, every file above. No streams: tables, wire, card and specs change in order.

## Risks

- A new table flag without `Rank` fails `TestFieldLabels` (intended). A new git canon without a `gitRanks` entry
  likewise.
- Same flag, different meaning per verb (docker `-a` on ps vs prune, gh `--label` on list vs create): one rank per
  flag by spec; error promotion covers the dangerous case. Accept.
- `--force` on the ADE worktree remove scenario changes what that flow runs; fallback in Tests.
- Outside view quoting differs from the agent's text; copy keeps the verbatim text. Q4.
- Wire enum change: approval items live in memory only; no migration.

## Owner questions (defaults)

1. Headline stays verb then target on one line ("run alpine", "pr merge #12"), the target as the first content and the
   largest chips? Or target before the verb? Default: verb then target.
2. Bands in this order: target, target scope (namespace, selector), main input, effects (danger flags, dry run),
   runtime (ports, env), storage (mounts, redirects), display, minor options last? Default: yes.
3. Danger flags as an "Effects" pill block right under the main input, each pill with its hint on the same line, label
   never repeated? Default: yes.
4. Outside-subset command shown formatted and highlighted from its argv (quotes may be normalised), copy button copies
   the agent's text verbatim? Default: yes.
5. git `-C` directory dropped from the rows because the header shows the same folder? Default: yes.
6. Read-only mount: one green `ro` lock badge, no note; read-write: amber `rw` badge plus "The container can change
   these host files."? Default: yes.
7. Note rewrites in D3 (no note repeats its label or value)? Default: yes; reword after the screenshot review.
8. curl header strip shows the host twice in the story (env named like the host): leave (header out of scope)?
   Default: leave.
