# Requests to session 1, wave 6

Detail of each is in the named plan.

- `P1040.md`: step L0, additive `kira-process` and `kira-os` edits (text, foreground group, process folder, hang-up default).
- `P1041.md`: move the proxy dial code of `kira-svc-docker` to a shared base crate; workspace and lock lines for four
  crates, `rmcp` and `schemars`; cap log target `rmcp` at `warn` in `kira-log`.
  Proxy dial code: done, in `kira-proxy`; the sandbox proxy dials through it (`UserRoute`).
- `P1042.md`: workspace lines and `croner`; small moves out of `kira-studio` and `kira-ops` into `kira-base`, public
  `read_yaml` in `kira-config`; P1030 `ops` usable without a repository session; P1044 implements `RepoFiles`.
