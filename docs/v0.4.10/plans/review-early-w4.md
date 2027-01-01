# Early review, wave 4: what landed ahead of P1026, P1027 and P1028

Base `52fecc94c6` (parent of `be62d786c9`, the first early commit), tip `2b19ba16b5`. Area: `kira-svc-docker`,
`kira-release`, `kira-os`, `kira-svc-system`, `kira-git-porcelain`, `kira-svc-gitclient`, `kira-svc-gitcred`, the
additions to `kira-process`, `kira-assembly/src/failure.rs`, several images on the macOS pasteboard in `kira-app`, and
the macOS test step in `pr.yml`. The runner client part of `42cc90e801` belongs to the P1025 review.

Findings come from reading each file beside its Go original, `primitives.md`, `families.ts` and `codegraph_explore`.
One probe: Node's WHATWG URL parser, for the characters an `ssh:` path keeps. No suite, build or lint was run. Nothing
here ran on macOS.

Count: 1 important, 13 minor. Crates are in `apps/kira-space-gpui/crates/`.

No finding in: askpass (`kira-svc-gitcred`: folder and socket modes, token compare, limits, zeroized answers, no
logging), all git parsers, the commit store, the remote key, `kira-release` (index, one-minor step, retention),
metrics, `failure.rs`, the pasteboard change, `kira-process` additions. The `private_pasteboard` filter matches its
test. Docker recreate and rollback match Go.

Known and written in the plans, so not counted: an `https://` or SOCKS proxy is an error; the shared in-flight and
`Batch` seams wait for the wiring.

## Important

### 1. The remote command of an ssh engine is not quoted or decoded

`kira-svc-docker/src/engine/endpoint.rs:251` (`ssh_argv`). ssh joins the words after the host and gives them to the
remote shell. The docker CLI quotes each of them for that shell and decodes user and path first. This code passes
`--host=unix://{url.path()}` as it stands, and user and path stay percent-encoded. The URL parser leaves `;`, `|`, `$`,
`(`, `)` and `&` unescaped. The comment "as the docker CLI starts it" is not true.

Failure: a context or `DOCKER_HOST` of `ssh://host/run/x.sock;touch$IFS/tmp/y` runs the second command on the remote
host. An imported context is enough, and opening the Docker panel triggers it. Without bad intent:
`ssh://host/run/my%20docker.sock` asks for a socket named `my%20docker.sock`, and `ssh://us%40er@host` logs in as
`us%40er`. Both work in Go.

Direction: percent-decode user and path, then quote each remote word with `kira_process::shell::quote`, the shared
owner. Refuse a path that is no UTF-8 after decoding. Test the argument list with a space and a `;`.

## Minor

### Docker engine

1. `kira-svc-docker/src/engine/client.rs:98` sets no idle connections for ssh, so each request starts an ssh login. Go
   keeps idle ones for 30 s. A list makes 2 calls and a recreate about 10. Parallel logins can meet sshd's
   `MaxStartups` and fail at random. Direction: `pool_idle_timeout` of 30 s with a `pool_timer`. The other transports
   have no pool timer either.
2. `kira-svc-docker/src/engine/connector.rs:81` leaves `stderr` of the ssh link at `None`. A refused key shows as a
   closed connection. Go puts ssh's own line, "Permission denied (publickey)", in the error. Direction: keep a bounded
   stderr tail and add it to the dial error.
3. `kira-svc-docker/src/engine/proxy.rs:40`: the matcher ignores a `NO_PROXY` entry with a port, such as
   `engine.corp:2376`. Go honours it. The engine the user excluded is then reached through the proxy. `.foo.com` also
   matches `foo.com` itself, unlike Go. Direction: check entries with a port before the matcher, and test both.
4. `kira-svc-docker/src/engine/endpoint.rs:231`: `tcp://host` has no known default port, so the dial fails with an
   invalid address. Go uses 80, or 443 with TLS. The path of a `tcp://host/prefix` engine is dropped; Go prefixes each
   request with it. Direction: default the port by TLS, and carry the path or refuse it.
5. `kira-svc-docker/src/raw.rs:23`, used at `edit/mod.rs:88` and `:121`: an inspect answer that cannot be read becomes
   an empty default. The edit dialog then shows a container with no image, mounts or ports. Unreadable list rows vanish
   without a log line. Direction: an inspect that does not decode is an error; log a dropped row once.
6. `docs/architecture/cli-credentials.md`: line 16 allows the client key through `rustls-pki-types` (`engine/tls.rs`,
   guard N33). The last bullet still says only `go-connections/tlsconfig` opens key material, and `CLAUDE.md` says only
   the CLI's own library. Plan P1026 took the decision; the text contradicts itself. Direction: correct the bullet, and
   have the user confirm the `CLAUDE.md` rule covers this.

### Git

7. `kira-svc-gitclient/src/recording.rs:165` and `:194`: a caller that drops a buffered `run` (a `select`, a timeout)
   kills git, and `Drop` closes the record as OK. The operation log shows success for a killed command. The OK is right
   only for a streaming reader that stopped early. Direction: a dropped buffered run ends as cancelled.

### System

8. `kira-svc-system/src/keep_awake/caffeinate.rs:78`: a `set` dropped while `caffeinate` starts leaves `held` false and
   the token in `child`. The next `set` overwrites it, and dropping a `CancellationToken` does not cancel it.
   Failure: a cancelled toggle call, then on and off again: the first child lives on and the machine stays awake until
   the app ends. The comment "a caller that is gone dropped the driver too" is wrong for this case. Direction: call
   `release` at the start of `acquire`.
9. `kira-os/src/auth/local_auth.m` maps every error it does not list to "unavailable", and
   `kira-svc-system/src/local_auth.rs` then grants a confirmed call. Go treats each failed sheet as cancelled. The plan
   wants this for an app signed ad hoc only. Failure: any other code, such as an invalid context or "not interactive",
   lets the in-app confirmation replace Touch ID on a Mac that has it. Direction: list the codes that mean "cannot
   ask", log the code, and make the default a refusal.

### Duplication

10. `kira-svc-docker/src/lib.rs:18` (`hex_digest`) writes SHA-256 as hex by hand. `kira-config/src/lib.rs:49`,
    `kira-files/src/service/copy.rs:43`, `kira-runner-proto/src/message/session.rs:112` and
    `kira-process/src/socket.rs:44` do the same their own way. No owner exists. Direction: one helper in `kira-base`
    with a `primitives.md` row.
11. `kira-svc-docker/src/frames.rs:23` (`Framer`) repeats the line cutting of `kira-process/src/lines.rs`
    (`LineWriter`): a partial buffer, the rest of a long line dropped, the `…` mark. Real differences are the cap (64
    KiB against 16 MiB) and raw bytes with a timestamp. Direction: give `LineWriter` a cap and a bytes output, and
    build `Framer` on it.
12. `kira-git-porcelain/src/branch_list.rs:18` repeats the `for-each-ref` arguments that `inventory.rs` already builds
    in `branches(format, sort)`. A change to the excluded refs must be made twice. Direction: make `branches`
    `pub(crate)` and call it.
13. `kira-svc-docker/src/edit/spec.rs:13` and `kira-ops/src/docker/resources.rs:27` both cut a container id to 12
    characters, and only the second drops `sha256:`. The P1026 writer ran no reuse search. Direction: one owner in a
    crate both may use, when the wiring phase touches them.
