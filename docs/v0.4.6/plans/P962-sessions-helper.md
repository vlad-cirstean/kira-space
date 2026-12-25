# P962 helper status

Helper session writes here.

## Status

- Running 2 agents (limit 2): P965 B0 benches (wt-1); P965 L6 shell and gallery (wt-2).
- Landed: P964 A to E with review fixes, P965 L0 look harness with review fixes.
- Found by L6: GPUI rem was 12 px (web 16), `vendor/gpui-component/src/root.rs`. One-place fix in progress.
- P965 queue: B1, L5, L2, join. L1 and L4 went to session 3, L3 to main.
- P964 not Done: `check:phase` red on `lint:dup` and on N27 in `.github/workflows/cache-warm.yml` (CI owner).
- P967 packet D held on local `stream/p967` until P964 and P965 are Done.
- `lint:dup` red (`family.truncate`, `rs.prod`, `ts.test`); needs an owner decision on small clones.
