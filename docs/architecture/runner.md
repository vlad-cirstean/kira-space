# Kira runner

Kira runner: static Go daemon that owns agent processes, survives desktop restarts, serves one wire protocol. Plan: `docs/v0.3.32/plans/P842.md`. Each P842 Part appends its section.

## Protocol (P842 Part 1)

- Package `internal/runner/proto`. Imports nothing from Kira; depguard rule `runner-lean` in `.golangci.yml` limits `internal/runner/...` and `cmd/kira-runner` to stdlib, a short internal list and the runner dependencies.
- Handshake on the raw link, before multiplexing: client sends magic `KIRARUN1`, then frame `Hello{proto, minProto, kiraVersion}`. Runner answers `HelloAck{proto, runnerVersion, host}` or `HelloReject{reason, supported[min,max]}`. Bad magic gets no reply.
- Runner speaks exactly one proto (`CurrentProto`, 1). Client speaks `[minProto, proto]`; accepted when the runner proto lies inside. Handshake reads exactly its own bytes, so smux frames may follow at once.
- Frame = uvarint length (max 1 MiB, `MaxFrame`) plus one CBOR map (`fxamacker/cbor/v2`). Key `t` is the message type id. Decode limits: nesting 16, array 4096, map pairs 256, duplicate keys, tags and indefinite lengths rejected, trailing bytes rejected. Unknown fields are ignored. Unknown type gives `*UnknownTypeError` with the frame consumed; reply with `Error{unsupported}` (`Reply()`).
- Message registry: `messages.go`, `register[T](id)` in `init`. A message is a struct embedding `Head`. `Marshal` sets `t` on a copy.
- After the handshake both sides wrap the link in `xtaci/smux` (`MuxConfig`: version 2, keepalive 10 s, timeout 30 s, stream window 256 KiB, frame 32 KiB). The first stream the client opens is the control stream (`OpenControl`/`AcceptControl`); either side may open further streams.
- Fuzz: `FuzzFrameDecode` (no panic, decode-encode-decode equal), `FuzzHandshake` (never hangs, accepts only supported hellos). Handshake stalls end by context or `HandshakeTimeout` (10 s), which closes the link.
