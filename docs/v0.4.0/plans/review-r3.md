# v0.4.0 review round 3

Base `c2039bf02` (main at v0.3.40 close, last reviewed). Tip `f1ce2df77`. Scope: full diff
`c2039bf02..f1ce2df77`, extra weight on round 2 fixer commits (`fbb356831..f1ce2df77`) and round 1
fixer commits (`1cd114461..4ee16ecf8`).

Totals: 5 important, 2 pre_existing, 5 nits.

No new defect found in: `SettleFacts` barrier before `superviseCrash` (`supervise.go:78-84`), since
Tracker emits the end fact before the crash handler (`tracker.go:1049-1059`), the goroutine holds no
lock, and on `Close` the worker outlives `wg.Wait`; `taskWatch.writer` two-window rule
(`taskwatch.go:393-421`); `--no-X` negation, `--` end-of-options, `-C` and abbreviation handling in
`parseFlags` and `gitKnown` (an abbreviation Kira reads as known resolves to the same flag in git, or
git refuses it as ambiguous). The Linux sandbox is advisory (`known-open-items.md`), so there is no
bwrap profile to compare with Seatbelt.

1. **important**: exec git recurses into submodules whose config and hooks the agent controls.
   `apps/kira-space/internal/execcmd/git.go:111-133` lists `recurse-submodules` for fetch, pull and
   push (`push` as a value flag). At base, exec git took a flat allowlist that had none of these;
   this chapter's deny-list opened them. Scenario: the agent commits a gitlink `sub` whose gitdir is
   `sub/.git` in its worktree, or `<common>/modules/sub`. The sandbox denies neither, only
   `<common>/hooks` and `<common>/config`. The agent writes `sub/.git/hooks/pre-push`, or sets
   `core.sshCommand` in the submodule config with an `ssh://` remote. Then
   `exec git push --recurse-submodules=on-demand origin main` runs `git push` in `sub`, outside the
   sandbox: the pre-push hook runs (non-hardened tasks get no `core.hooksPath` override), and
   `core.sshCommand` runs in every profile. `exec git fetch --recurse-submodules origin` and pull do
   the same through the submodule fetch. Fix: refuse `--recurse-submodules` in every spelling but
   the `--no-` form for exec verbs. Add `-c submodule.recurse=false -c fetch.recurseSubmodules=false
   -c push.recurseSubmodules=no` in `runPlanned`, so the fetch default (`on-demand`) cannot recurse
   either. Add the flag to the sweep test.

2. **important** (when a toolchain preset grants a PATH dir): `pull -s NAME` / `--strategy=NAME` runs
   `git-merge-NAME` from PATH. `git.go:121-122` accepts any strategy value. git merge loads custom
   strategies from `git-merge-*` programs on PATH. Toolchain presets make `~/.cargo/bin`, `~/go/bin`
   or `~/.nvm` writable (`known-open-items.md`, "Toolchain presets grant writes"). So
   `exec git pull -s x origin main` runs an agent-written `git-merge-x` on the host at once. Before,
   the agent had to wait for the user to run it. At base, pull allowed only `--ff-only`. Fix: accept
   only builtin strategy names (`ort recursive resolve octopus ours subtree`) for `-s`/`--strategy`,
   the separate-value form included.

3. **important**: Seatbelt path denies on git files can be bypassed by renaming a parent directory.
   `internal/agentsandbox/profile.go:215-229` grants `subpath <common>` and denies only
   `<common>/hooks`, `<common>/config` and the `GitProtect` literals. Seatbelt checks the path a call
   names, not the inode, so renaming an ancestor is not a write to the denied literal. Scenario (any
   write profile): `mv <common>/worktrees/feat <common>/worktrees/feat.x && ln -s $TMPDIR/evil
   <common>/worktrees/feat`, with `$TMPDIR/evil/commondir` pointing at a common dir whose `config`
   sets `core.hooksPath` or a `filter` driver. Kira's background git in `app-wt/feat` (status, rebase,
   merge prompt) then reads that config. Main-worktree runs (`write_main.sb`) can also
   `mv .git .git.old` and plant a `.git` symlink or pointer. This defeats the round 1 hooks/config
   deny and the round 2 `GitProtect` deny together. The same holds for exec git's `GIT_COMMON_DIR`
   pin, since that names a path. Fix: deny `file-write-unlink` (rename source) on each ancestor of a
   protected path inside the grant: `<common>` itself, `<common>/worktrees` and each existing
   `<common>/worktrees/<name>`. Note that the last one interacts with finding 4. Alternatively, make
   Kira's own git independent of on-disk pointers (finding 5). Verify on a Mac.

4. **important**: `GitProtect` breaks `git worktree remove` for every worktree that existed at launch,
   and can leave it half-deleted. `internal/agentsandbox/policy.go:222-238` denies `file-write*`, which
   includes unlink, on `<common>/worktrees/<name>/{gitdir,commondir}` and the linked `<wt>/.git`.
   `ade.md:254` and `ade-agents.md:41` say an agent removes its worktree with Bash
   `git worktree remove`; `owner.go:45` and `sandbox_tui.go:148` say add and remove work. Scenario:
   the agent runs `git worktree remove ../app-wt/feat` on its own task worktree, made by Kira before
   launch. git deletes the work tree files, fails to unlink `.git`, then deletes `HEAD`, `index` and
   the rest of `worktrees/feat` but fails on `gitdir` and `commondir`. The result is a folder holding
   only `.git` and a broken admin dir. The row stays, since the folder exists. `git worktree prune`
   and `repair` fail the same way. `TestEnforceWorktreeInTaskFolder` covers only `worktree add`.
   Fix: deny only the operations that rewrite or recreate the files (`file-write-data`,
   `file-write-create`) and keep unlink allowed, if Seatbelt splits them as needed (verify on a Mac).
   Otherwise move the check to Kira (finding 5) and drop the literals. Either way, update the two docs.

5. **important**: the recorded gap is not acceptable as documented only; a cheap fix exists. In
   `known-open-items.md:370`, the agent-made worktree pointer can redirect Kira's own background git
   to an agent-written config. Reconcile adopts such worktrees as rows (`adoptDraftRow`,
   `placeWorktrees`), and Kira then runs status, diffs, rebase and merge-prompt git there.
   `core.hooksPath`, `filter.*` and `diff.external` from that config run unsandboxed. Kira already
   pins `GIT_COMMON_DIR` for exec git (`gitintercept.go:171-174`). Fix: set
   `GIT_COMMON_DIR=<Summary.CommonDir>` on every `RepoEntry` spawn (one seam in
   `gitsession`/`gitclient.Spec.Env`; submodule children drop it through git's `local_repo_env`).
   When reconcile adopts or re-reads a linked worktree, check that `<wt>/.git` is a regular file
   naming a gitdir under `<common>/worktrees/` (not a symlink, via `Lstat`). Flag or skip the row
   otherwise. Only the user's own git stays uncovered; that part is acceptable as a known item.
   Combine with finding 3 for the main `.git` case.

6. **pre_existing** (security): the exec git remote positional is checked only for syntax, never
   against configured remotes. `CheckGitName("remote", …)` at `git.go:448`, `git.go:478` and
   `git.go:527` accepts any `[A-Za-z0-9_][A-Za-z0-9._/-]*`. git reads a name that is no configured
   remote as a URL, so a relative path selects the local transport. `runPlanned` sets no
   `GIT_ALLOW_PROTOCOL`, unlike `runLoose`. Scenario: in its worktree the agent runs
   `git init --bare x` and writes `x/hooks/pre-receive`. Then `exec git push x main` runs
   `receive-pack` in `x` and its hooks outside the sandbox. The hardened `core.hooksPath` override
   does not reach the receiving side. `gitLsRemote` says "A configured remote name only", but nothing
   enforces it. Fix: resolve `pos[0]` against the repo's remotes (`RepoEntry` meta already caches
   them) and refuse other names.

7. **pre_existing**: Kira's status recurses into submodules with agent-written config.
   `porcelain/status.go:12` runs `status --porcelain=v2` without `--ignore-submodules`. For each
   populated gitlink, git runs `git status` inside the submodule. That refreshes the index and can
   run the submodule config's `filter.<x>.clean` on racily clean files. `configOverrides`
   (`gitclient/runner.go:83-92`) blocks only `core.fsmonitor`. Scenario: the agent adds gitlink
   `sub` with `sub/.git/config` defining `filter.x.clean` and `sub/.gitattributes` `* filter=x`.
   The board's next status of that worktree runs the filter on the host. Fix: pass
   `--ignore-submodules=all` (or `-c diff.ignoreSubmodules=all`) on Kira's status and diff reads,
   and report submodule state some other way if the board needs it.

8. **nit**: the base-follow memo key does not hold everything `baseCands` reads, though its comment
   says it does. `apps/kira-space/internal/ade/basefollow.go:65-84` hashes tips only. `baseCands`
   (`basepick.go:84-91`) also drops rows stacked on the row (`descendants`) and archived rows.
   Scenario: B is stacked on followed row A, so it is excluded. The owner moves B's base to main and
   no tip moves. A's key is unchanged, so B is never offered until some tip moves. Fix: add each
   other row's parent link (and archived flag) to the key, or reword the comment.

9. **nit** (performance): `repoRootOfDir` now opens every registered repo and runs an uncached
   `git worktree list` in each, on every plan. `gitintercept.go:358-366` calls `best` per repo even
   after a root matched. `rawWorktreeList` is never cached (`gitsession/worktree.go:53-62`).
   `runGit` plans up to three times per call (`gitintercept.go:86-105`). With 20 registered repos, a
   siteRepo exec git spawns up to 60 `worktree list` processes and opens entries for repos no window
   holds. Fix: collect worktree paths once per plan, or reuse the live rows' worktree paths. Scan
   foreign repos only when they can hold a deeper path.

10. **nit**: pointer-file lists are duplicated and the comment saying they match is wrong.
    `profile.go:195-201` (`linkedProtected`: `.git`, `gitdir`, `commondir`, `locked`,
    `config.worktree`) and `policy.go:222-238` (`gitProtected`: no `locked`, plus the common dir's own
    `commondir` and `config.worktree`) name the same pointer files twice. The new comment
    "The profile denies the same files through Policy.GitProtect" is false for `locked`. Fix: one
    list of pointer names that both build from, or a correct comment.

11. **nit**: `goneVerdict` reads any `Lstat` error as "folder removed". `gonerow.go:61` checks
    `err == nil`, so `EACCES` or `EIO` on an existing worktree folder sends a merged row to the
    merge check and can detach it. Fix: treat only `errors.Is(err, fs.ErrNotExist)` as gone; on
    other errors return "" with no memo.

12. **nit**: `gitFlagValue` reads pull's `-r` as boolean, but git gives `--rebase` an optional
    attached value. At `git.go:162-173`, `-rs X` makes Kira consume `X` as a strategy value while git
    reads `rebase=s` and `X` as a positional. git then refuses the invalid rebase value, so nothing
    escapes; the split still differs from git's. Fix: treat `r` as ending the cluster (rest attached)
    for pull.

Dimension 4 (duplication, dead code, stale docs): findings 10 and 4 (docs claiming worktree remove
works). Nothing else: no stale i18n or contract keys for removed actions in the round 1 and 2
diffs.
