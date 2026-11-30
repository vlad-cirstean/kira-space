# P763 before/after screenshots

One-off evidence, not baselines. Script: `apps/kira-space/tests/visual/links-redesign.spec.ts`, same file run in both trees, deviceScaleFactor 2 (`scale: 'device'`), webkit `visual` project.

- `before/`: chapter commit c16a5a0c6 (P767), old pill strip.
- `after/`: P763d tip. One CSS multi-column flow (`column-width` 200px, 28px gap, 22px between stacked boxes, `p-1.5` inside cards). A category is split into whole boxes of at most 5 rows, evenly (10 PRs are 5+5, 7 are 4+3). Every box repeats the icon and title header and never breaks across columns, so cards are never fragmented. One left edge: header icon, card border and related group share it, and card rows and related rows share one text indent (both groups have a 1px border and the same padding; the related border is transparent). Main links in a border-only card, related rows on open ground, host on every row. Dialog links are capped at 18rem and scroll inside; the flow sits inside the scroller so columns follow the width, not the cap.

Scenario: one task with 13 listed rows plus the Jira slot (14 links): PRs (merged, open), Jira key with no title (PAY-130), closed issue, branch, deployment, Notion, Confluence, Slack, Teams, Figma and two other links. Data is hand-built with `category` and `face` (the old UI ignores both).

Pairs (same file name in `before/` and `after/`):

- links-wide-details.png: Details tab, 1500px window (the strip is about 1060px wide inside the panel).
- links-medium-dialog.png: Move dialog, 1100px window.
- links-narrow-dialog.png: Move dialog, 420px window.

- links-wide-details-10pr.png (after only): same view with 10 pull requests, 22 links; the PRs are two whole 5-row boxes side by side, other sections keep their own height.

The after wide shot is the 14-link, 1500px view showing the column use. Main rows (detected: PRs, branch, deployment, Jira slot) show status; stored rows are related and show none.
