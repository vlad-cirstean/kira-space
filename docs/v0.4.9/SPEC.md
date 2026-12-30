# v0.4.9

Follow-up to v0.4.7. Owner, 2026-12-28: "Start fixing it, but don t close the chapter as there will
be more work". First phase is `P983`. Branch: `chapter/v0.4.9`. More phases follow; no close phase
until the owner asks. v0.4.8 is skipped: a dropped plan still holds `chapter/v0.4.8` on GitHub.

| Phase | Scope | Status |
|---|---|---|
| P983: Fix the Linux Rust cache warm | The `rust` job of `cache-warm.yml` fails on `main` (run 52240857460, sets `dev` and `release`): `kira-ui`'s build script reads `node_modules/@vscode/codicons`, and the job installs no packages. Check every other place that compiles the workspace without them. Also drop the resolved `install smoke (macOS)` open item: the v0.4.7 release run (52240872476) passed it. Result: the `rust` warm job runs the setup action first; guard N31 holds the order. Branch test run 52249180996: both `warm rust` jobs passed (cancelled before the Mac job). | Done |
| P984: Keep only the newest Go build caches | Owner, 2026-12-28: keep 1-2 older builds. The Go build cache is saved per commit, so each warm of `main` adds about 1.1 GB. The cache warm deletes all but the newest two entries per OS on `main`; no other cache family. Result: `scripts/trim-go-caches.sh`, run by the last warm job; other refs only dry-run. Branch run 52257040395 listed `main`'s entries through the real API, all jobs green. A real delete is first seen on `main`, once an OS has a third entry. | Done |
| P985: Popup panels close on an outside click | Owner, 2026-12-30: the add task panel does not close on an outside click, and "why isn t any popup panle using the same base container that can do that?". One shared base for popup panels that dismisses that way; move every panel onto it, not only add task. Widened the same day: "take any popup, dialog tooltip etc. Each one should use the same base component so that behaviour is consistant", with a thorough sweep for components that do not. Desktop app | Open |
| P986: "Last said" in the task list | Owner, 2026-12-30: "last said looks the same as the actual message and it s not ok. Also the full answer should be shown on hoover". Desktop app | Open |
| P987: Task view redesign | Owner, 2026-12-30: clicking a task makes its sessions the tab itself; task details and activity become a toggleable, fairly slim panel on the right. "Feel free to redesign things that don t fot this mew design". Desktop app; the phone app stays unless the owner says otherwise. Show the owner screenshots when done | Open |
