# P962 review: stream C early work (credential paste, shell words, mask review rules)

Base `b39f3793`, tip `2b79eb73`. Tier high (secrets), read in full. All findings state: open.
Paths are under `apps/kira-space-gpui/crates/kira-studio/src/` unless they start with `packages/` or name another crate.

Counts: critical 0, important 1, minor 4.

Method: each function read against `credentialPaste/parse.ts`, `packages/shared/domain/maskReview.ts`, `ConnectionMaskReview.vue` and
the source of npm `shlex`. Two web results run with `bun` (marked). Reuse: `primitives.md`, `families.ts`, `codegraph_explore`. No Rust
compiled or run. Vectors: all 53 table rows of `credential-paste.spec.ts` and its 4 other tests are ported. Mask review has no web unit
vectors, so none is missing. Word lists, flag tables, prefix, regexes, notes, dedupe, port and host split match the web.

## Important

- **C-1** `shell_words.rs:145,149`. The two shell splitters disagree: this one breaks `\u` surrogate pairs. Each half goes through
  `char::from_u32` alone and becomes U+FFFD. Web gives `😀` for `$'\ud83d\ude00'` (run); D's `kira-api/src/curl/shell.rs` decodes over
  UTF-16 and agrees with the web. Failure now: `mysql -u u -p$'\ud83d\ude00x'` fills a wrong password, no sign of it. Failure after
  the merge, if this file is the kept one: a browser "copy as cURL" body with an emoji (always written as two `\u` halves) is corrupted.
  Rest of the rules agree in both copies. Fix: keep D's UTF-16 decode in the shared file and D's `ansi_c_and_double_quotes_decode`
  test; delete the other copy.

## Minor

- **C-2** `connections/paste.rs:274,348,393,457`. `str::trim` is not JS `trim`: it keeps U+FEFF. Only a BOM at the very start of the text
  is stripped. Failures: two pasted BOM files joined, `user=a\n\u{feff}pass=b`: web finds both, here `before` is not blank and the password line is
  dropped as unrecognised; `password=abc\u{feff}`: web gives `abc`, here the password keeps an invisible character and login fails.
  Fix: `sql/split.rs:29` `is_space` already is that exact rule (`pub(super)`); lift it to a shared place and use `trim_matches`. D-1 needs it too.
- **C-3** `connections/paste.rs:40,46,79`. Derived `Debug` prints `Value::Plain`, and a plain value can be the password. `mysql -u root -p hunter2`
  (detached `-p`, a common slip) makes `hunter2` a positional database; `hunter2 alice` makes it a username. `{paste:?}` then prints it,
  against the module comment. No caller logs it today. Fix: hand-written `Debug` for `Value` that hides both variants.
- **C-4** `mask/review.rs:48`. Every rule name is lower-cased again for every column, with an allocation each. 10,000 live columns and 200 rules
  is up to 2 million allocations per `rows` call, and a GPUI view that calls it from `render` pays that per frame. Fix: build one map of
  lower-cased rule name to kind first, keeping the first rule of a name.
- **C-5** `mask/review.rs:83`, `connections/paste/cli.rs:147`. Two more hand copies. Trimmed case-blind "contains" is the matcher of F-2 (five
  copies now): use the shared one once the owner lands it. The shell operator list is also in `kira-api/src/curl.rs:112`: move it,
  with the cut at the first bare operator, into the merged `shell_words`.

## Not findings

- `Secret` lacks a read that does not empty it; the "show password" toggle needs one. Already requested in `requests-P962-helper.md`, as are
  the `primitives.md` rows.
- Notes, labels and `unrecognised` never carry a pasted value: checked on every push. Passwords become `Secret` in `finish`; nothing logs.
- Regexes run in linear time and input is capped at 8 KiB: no backtracking risk from a hostile paste.
