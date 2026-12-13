A playbook is a markdown file the orchestrator reads and follows by judgment. Kira stores, lists, imports and edits it. Kira never runs, checks or applies it. Every file is valid; only text that is not UTF-8 is refused. Any markdown file here except this one is a playbook, so keep notes elsewhere. The file name without `.md` is the playbook id, fixed when the file is created.

Conventions, all optional:

- `# Title`: the first level-1 heading is the name. Without one the name is the id.
- Text before the first `##`: purpose and general hints.
- `## Phase`: each level-2 heading is one suggested phase, in file order. Its body is the goal and free hints. `###` and deeper headings are hints inside the phase.
- `Done when: ...` line in a phase: its done criterion.
- `Status: <status name or id>` line in a phase: a hint the orchestrator may apply. Kira never reads it.

Example:

```markdown
# Release check

When to use this playbook: before cutting a release.

## Verify

Run the full test suite and read the failures.

Done when: every test passes.

## Publish

Tag the release and push the tag.

Status: In review
```
