# P763 before/after screenshots

One-off evidence, not baselines. Script: `apps/kira-space/tests/visual/links-redesign.spec.ts`, same file run in both trees, deviceScaleFactor 2 (`scale: 'device'`), webkit `visual` project.

- `before/`: chapter tip c16a5a0c6 (P767), old pill strip.
- `after/`: P763 tip, stacked category sections, main card, related rows, host on every row.

Scenario: one task, 12 listed rows plus the Jira slot (14 with the detected ones counted as in the real list): PRs (merged, open), Jira key with no title (PAY-130), closed issue, branch, deployment, Notion, Confluence, Slack, Figma and two other links. Data is hand-built with `category` and `face` (the old UI ignores both).

Pairs (same file name in `before/` and `after/`):

- links-wide-details.png: Details tab, 1500 px window.
- links-medium-dialog.png: Move dialog, 1100 px window.
- links-narrow-dialog.png: Move dialog, 420 px window.

In the after set only the Jira slot and detected rows are main (raised card, status shown). The merged and open PRs, branch and deployment are detected rows and show status; stored rows (PAY-130, closed issue) are related and show none.
