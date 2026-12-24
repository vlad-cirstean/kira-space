# P963 unfinished work

Unfinished, unverified, unreviewed. Writer stopped on owner request (token use).

- `P963-required.patch`: net diff of local branch `wire/P963-required` from `978c45775b`. Completeness check
  (`wire-wt-2`), required wire fields, two mock fixes.
- `P963-mocks-uncommitted.patch`: uncommitted mock edits in the `wire-wt-2` worktree, nine UI spec files.

Apply: `git apply --3way <patch>`, required first. Then run the touched specs; land fields and mocks in one push.
