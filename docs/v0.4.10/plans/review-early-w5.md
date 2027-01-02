# Early review, wave 5: code hosts, change request store, content search

Commits `dce545d836` (`kira-svc-githost`, `kira-svc-changerequests`) and `9510c3a305` (`kira-file-search`), each against
its parent. Pinned tip `9510c3a305`. None of the three crates is wired, so no finding reaches a user yet.

Findings come from reading each file beside its Go original, `primitives.md`, `families.ts`, `codegraph_explore`, and
the parser sources of Go's `regexp/syntax`, `regex-syntax` 0.8.12 and `azure-cli-core` 2.94.1. Nothing was built, run,
tested or linted: no failure below was reproduced. `src/tests.rs` and `azure/tests.rs` were read by test name only.

Count: 2 important, 10 minor. Crates are in `apps/kira-space-gpui/crates/`.

No finding in: credentials (no token command, credential variable, credential file or auth header; the environment
passes through), `gh` arguments (`-f` against `-F`, path escapes), `az` arguments but minor 1, error tables, rate limits,
write timeouts, discovery caches, remote parsers, the open-URL check, Azure paging, votes and threads, the SQL and prune
order of the store, and the channels of the search (a stop drains, no reader stays blocked).

## Important

### 1. A class with `\w-.` is refused or matches other text

`kira-file-search/src/pattern.rs:190` (`translate`, `escape`). In a class, `\w`, `\d` and `\s` become bare ranges, and
a `-` after them is copied as it stands. Go reads a `-` after a class escape as itself. `regex` reads it as a range that
starts at the last character written: `_` for `\w`, the space for `\s`. `\d` ends in a full range and is safe.

Failure: `[\w-.]+`, the usual class for a host or file name, becomes `[0-9A-Za-z_-.]+`. `_` is above `.`, so the
search fails with an invalid range; Go searches. `[\w-a]` becomes `_-a`: it no longer matches `-`, and matches a backtick. `[\s-a]` becomes ` -a`, which
matches digits, capitals and most punctuation, with no error. `testdata/queries.json` has only `[\w.-]+`.

Same cause, rarer: `[+--]` is the range `+` to `-` in Go, with the comma; lines 137 to 140 write two literal `-`.
`[+-\w]` is refused by Go; here it is the range `+` to `0` and matches other text.

Direction: inside a class, write the escape as a nested class (`[0-9A-Za-z_]`) and a `-` that follows one as `\-`. Read
`lo-hi` as one unit, so `--` is escaped only when it is no range end, and a class escape as range end is refused. Add
these patterns to `queries.json` with answers from Go.

### 2. One null in a partial GraphQL answer stops the sync at that page

`kira-svc-githost/src/github/sync.rs:42` (`Nodes<T>`, used for `latestOpinionatedReviews` and `commits`). `nodes` is a
`Vec<T>` with a default only for a missing key. GitHub's schema types both lists as nullable with nullable elements
(`testdata/github-schema.docs.graphql:46326` and `:47322`). `Client::graphql` accepts data beside errors, and that is
where such nulls come from. Go decodes null to the zero value.

Failure: one pull request whose last commit or a review cannot be read gives `"nodes":[null]`. The whole page of 100, or
the batch of checks, becomes "GitHub returned an unreadable response". The cursor does not move, so each later sync fails
on the same page. Go stores the page and leaves that one field empty.

Direction: `Vec<Option<T>>` with `crate::null_default`, as the outer `nodes` at lines 191 and 212 have. Test a page with
both nulls.

## Minor

### Code hosts

1. `kira-svc-githost/src/azure/client.rs:125`: `az` replaces an argument that starts with `@`, or has `=@`, by the
   content of the file named after it (`_expand_file_prefixed_files`). The branch goes in as it stands. A branch
   `@notes/todo` with such a file under the working folder asks for a branch named after the file's text, sends that text
   to Azure and finds no pull request. Whoever pushes a branch picks the name. Go has the same fault. Direction: one
   argument, `--source-branch=refs/heads/<branch>`; `az` splits at the first `=` only and keeps a full ref.
2. `kira-svc-githost/src/links.rs:74` refuses a space anywhere. Go's `url.Parse` accepts one in the path. A pasted
   `https://dev.azure.com/org/My Project/_git/repo/pullrequest/5` opened in Go and is no link here. Azure project names
   often hold a space. Direction: refuse a space in scheme, user and host only.
3. `kira-svc-githost/src/github/errors.rs:14`: `"errors": null` in an error body fails the decode, so the host's own
   message is lost for the fallback text. Go keeps it. Direction: `null_default`.
4. Duplication: `kira-svc-githost/src/links.rs:58` is a second URL splitter by the rules of Go's `net/url`, with its own
   scheme, user, port and escape checks. `kira-git-porcelain/src/remote.rs:71` (`parse_url`) is the first, and
   `kira-svc-configsync` uses it. They already differ: `parse_url` takes a space in the path, and this one does not
   (minor 2). Direction: one splitter that also gives the written path, port and query; extend `parse_url` or move it
   to a shared owner, with a `primitives.md` row.
5. Duplication: `kira-svc-githost/src/links.rs:29` (`query_escape`) repeats `kira-studio/src/api/template.rs:34`, both
   Go's `url.QueryEscape`. `kira-core/src/percent.rs` is the percent coding owner on the app side. Direction: one
   function in a crate both sides can use.
6. `scripts/check-conventions.ts` (`N35_ANY`) is called the twin of G5 but lacks two of its literals: `.config/gh` and
   `azureProfile`. A read of `~/.config/gh/config.yml` passes the guard. Direction: add both, with a spec line each.

### Content search

7. `kira-file-search/src/scan.rs:60`: all readers share one `Regex` and call it once per line. The library keeps scratch
   space in a pool with a fast path for one thread; the others go through locks. Cost on many cores is not measured.
   Direction: clone the `Regex` per reader, as the library's docs advise, before the speed figure P1032 asks for.
8. `kira-file-search/src/scan.rs:131`: the token is checked before each file only. The risk table of P1032 says "before
   each file and each 1 MiB". A cancel during a slow expression waits for up to 8 MiB per reader. Go checks per file
   too. Direction: check in `find_in`, or correct the plan.
9. `kira-file-search/src/scan.rs:183` strips one `\r`, Go two. On a line ending `\r\r\n`, `a$` matches in Go and not
   here. Direction: strip the second, or record the difference.

### Store

10. `kira-svc-changerequests/src/store.rs:265` (`plan`, test code) is the second `EXPLAIN QUERY PLAN` reader after
    `kira-svc-oplog/src/tests.rs:189`. Direction: move it to `kira-svc-store/src/testkit.rs`.

## Status

Fixed: important 1 and 2, minor 1 to 9.

- Minor 4: no guard for a second URL splitter: `split_once("://")` has other honest uses, so the `primitives.md` row
  stands alone.
- Minor 10: waiting. The shared reader belongs in `kira-svc-store/src/testkit.rs` and replaces the one in
  `kira-svc-oplog`; another session is changing both crates.
