# P763 before/after screenshots

One-off evidence, not baselines. Script: `apps/kira-space/tests/visual/links-redesign.spec.ts`, same file run in both trees, deviceScaleFactor 2 (`scale: 'device'`), webkit `visual` project.

- `before/`: chapter commit c16a5a0c6 (P767), old pill strip.
- `after/`: P763b tip. Category sections tile across the width in an auto-fill grid (12rem column minimum, so 5 columns in the 1500px Details tab, 2 in the 1100px dialog, 1 in the 420px dialog). Main links in a raised card, related on open ground, host on every row. Dialog links are capped at 18rem and scroll inside.

Scenario: one task with 13 listed rows plus the Jira slot (14 links): PRs (merged, open), Jira key with no title (PAY-130), closed issue, branch, deployment, Notion, Confluence, Slack, Teams, Figma and two other links. Data is hand-built with `category` and `face` (the old UI ignores both).

Pairs (same file name in `before/` and `after/`):

- links-wide-details.png: Details tab, 1500px window (the strip is about 1060px wide inside the panel).
- links-medium-dialog.png: Move dialog, 1100px window.
- links-narrow-dialog.png: Move dialog, 420px window.

The after wide shot is the 14-link, 1500px view showing the column use. Main rows (detected: PRs, branch, deployment, Jira slot) show status; stored rows are related and show none.
