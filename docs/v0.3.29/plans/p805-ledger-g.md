# P805 ledger, Stream G

Comments kept over 2 lines, one entry each; line = first line at the commit that keeps it.

- scripts/rtk-setup.sh:2 (4 lines): install contract header, license constraint and pinning rules.
- internal/harness/opencode/facts.go:94 (19 lines): upstream probe results, user-level config behaviour with versions.
- internal/harness/opencode/facts.go:114 (21 lines): upstream probe results, hermetic launch behaviour per H-OC id.
- internal/terminal/bound.go:127 (3 lines): security note, cwd check is not a trust boundary.
- internal/terminal/session.go:224 (3 lines): ordered close protocol with its use-after-close constraint.
- internal/terminal/session.go:257 (3 lines): multi-step invariant, bounded leak on stuck shell.
- internal/terminal/session.go:327 (3 lines): ordering invariant, why OnChange fires from remove.
- internal/shell/closeflush.go:55 (16 lines): Wails hook one-shot loop constraint plus upstream webview-process workaround with trigger and known limitation.
- internal/shell/wails.go:43 (3 lines): construction-order invariant, why attach must follow application.New.
- internal/shell/wails.go:51 (3 lines): wire-binding constraint, why the adapter takes plain parameters.
- internal/shell/window.go:30 (4 lines): constraint list, key read at boot and WindowRuntimeReady timing.
- internal/shell/accel.go:5 (3 lines): upstream Wails accelerator behaviour that forces the modifier vocabulary.
- internal/shell/menu_test.go:51 (3 lines): what the test catches, SetAccelerator silent failure.

## Cross-stream

