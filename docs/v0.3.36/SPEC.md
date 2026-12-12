# v0.3.36

Chapter v0.3.36, branch `chapter/v0.3.36`, tag `v0.3.36`. First phase `P883` (highest phase: `P882`, chapter
v0.3.35 close). Starts from `main` at v0.3.35 (`134d6114f`).

Owner request 2026-12-12: fix the Pages workflow, drop the Needs you page entirely. Phases run in table order.
Owner 2026-12-12: do not close the chapter yet. No close row until the owner asks; the close phase is then
added as the last row and runs per root `CLAUDE.md` "Closing a chapter".

Owner rule 2026-12-11 (standing): after a chapter PR opens, also watch the post-merge workflows (release and the
rest). Only a failed release is fixed: in a new chapter with its own PR. Any other failing workflow is noted in
`docs/architecture/known-open-items.md` for the next chapter. Pages is that case from v0.3.35, fixed here by
owner request.

| # | Phase | Status |
|---|-------|--------|
| P883: Fix the Pages workflow | Pages failed on `main` after the v0.3.35 merge (run 48916062503, job `build`, step `Fill a missing shot from the last-good set, else a placeholder`; log: `gh api repos/vlad-cirstean/kira-space/actions/jobs/150443239896/logs`). Two site screenshot specs failed, `build proof window` and `build proof compare` in `apps/kira-space/tests/screenshots/build/proof.shot.ts`, with console errors `TypeError: Importing a module script failed.` (twice) and `Failed to load resource: ... 422 (Unprocessable Entity)`; the other 55 passed. Find the root cause (a v0.3.35 proof window change: title bar, `useTaskHue`, `boot.ts` board refetch, or the shot's mocks missing a new bridge call), fix it, and prove it by running the screenshots script on the build. Plan also checks `.github/workflows/pages.yml` and the shot harness for the same failure mode in other shots and states how a repeat is caught earlier (PR CI vs Pages only). | Not started |
| P884: Drop the Needs you tab (desktop and mobile) | Owner 2026-12-12: the agents that need you tab (the Needs you tab, in the agents module) was to go with the Agents tab (P865) yet still exists; drop it entirely. It applies to the mobile app as well: the mobile Needs tab and screen go too (owner 2026-12-12). Plan inventories every Needs surface (`ade/v2/needs/` page and `useNeedsAction`, its nav entry and route in `AdeShell.vue` and `adeBoardUi.ts`, the agents status item's click target in `AdeAgentsStatusItem.vue`, `AdeContextFields.vue`, the mobile app's Needs tab, screen, badge, items and footer and the tab bar that hosts them, mobile pairing, en.json keys, phone screenshot, docs) and removes the page and everything only it used, with no dead code or orphan strings left (`lint:dead`, catalog checks). Where an agent needing input must stay reachable (board row tips, notifications, the status item), the plan names the surviving path and the status item's new click target; it does not invent a replacement page. Tests: delete the Needs specs and mobile tab expectations, keep the coverage that input requests still surface elsewhere, and update the visual baselines in PR CI. Docs updated. | Not started |
