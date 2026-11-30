# P763 before/after screenshots

One-off evidence, not baselines. Script: `apps/kira-space/tests/visual/links-redesign.spec.ts`, same file run in both trees, deviceScaleFactor 2 (`scale: 'device'`), webkit `visual` project.

- `before/`: chapter commit c16a5a0c6 (P767), old pill strip.
- `after/`: P763c tip. One CSS multi-column flow (`column-width` 200px, `column-gap` 14px): category headers and rows fill balanced columns, so no section is stretched to the tallest one. Main links in a border-only card (no fill, border and radius repeat when a long card splits across columns), related rows on open ground, host on every row. Sections of up to 4 links never split. Dialog links are capped at 18rem and scroll inside; the flow sits inside the scroller so columns follow the width, not the cap.

Scenario: one task with 13 listed rows plus the Jira slot (14 links): PRs (merged, open), Jira key with no title (PAY-130), closed issue, branch, deployment, Notion, Confluence, Slack, Teams, Figma and two other links. Data is hand-built with `category` and `face` (the old UI ignores both).

Pairs (same file name in `before/` and `after/`):

- links-wide-details.png: Details tab, 1500px window (the strip is about 1060px wide inside the panel).
- links-medium-dialog.png: Move dialog, 1100px window.
- links-narrow-dialog.png: Move dialog, 420px window.

- links-wide-details-10pr.png (after only): same view with 10 pull requests, 22 links; PRs split over two columns, other sections keep their own height.

The after wide shot is the 14-link, 1500px view showing the column use. Main rows (detected: PRs, branch, deployment, Jira slot) show status; stored rows are related and show none.
