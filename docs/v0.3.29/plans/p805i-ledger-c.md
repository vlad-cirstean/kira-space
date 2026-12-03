# P805 iter2 ledger, Stream C

- apps/kira-space/internal/apivars/mask.go:9 (39 words): security model, why Replacer masks Rendered wire text.
- apps/kira-space/internal/bridge/adewire/wire.go:1 (41 words): package doc, wire contract.
- apps/kira-space/internal/bridge/adewire/wire.go budget: wire contract, one doc per field and value set.
- apps/kira-space/internal/apivars/resolve.go:51 (44 words): grammar, ParseReference all-or-nothing rule.
- apps/kira-space/internal/apivars/resolve.go:98 (50 words): multi-step invariant, sanitize and onResolved contract.
- apps/kira-space/internal/apivars/resolve.go:211 (35 words): multi-step invariant, nested secret refs.
- apps/kira-space/internal/apivars/resolve.go:413 (38 words): security model, stage 2 resolve.
- apps/kira-space/internal/preconnect/supervisor.go:144 (70 words): multi-step contract, Start.
- apps/kira-space/internal/preconnect/supervisor.go:470 (62 words): multi-step invariant, killEntry signalling.
- apps/kira-space/internal/mcpauth/token.go:99 (54 words): security model, plaintext helper mirror exception.
- apps/kira-space/internal/postman/body.go:176 (40 words): security model, imported src is attacker-controlled.
- apps/kira-space/internal/connfiles/file.go:1 (48 words): package doc, file format and source-of-truth rule.
- apps/kira-space/internal/localauth/localauth.go:1 (41 words): package doc, security model of the reveal gate.
- apps/kira-space/internal/postman/write.go:1 (59 words): grammar, the origin re-emit rule.
- apps/kira-space/internal/apifiles/lifecycle.go:277 (31 words): multi-step invariant, MoveItems copy-repoint-cut order.
- apps/kira-space/internal/httpclient/wire.go:1 (35 words): file doc, wire fidelity contract.
- apps/kira-space/internal/sessionrestore/sessionrestore.go:1 (32 words): package doc.
- apps/kira-space/internal/page/chunk.go:1 (45 words): package doc, wire format.
- apps/kira-space/internal/page/chunk.go:27 (61 words): wire format, Chunk buffer layout diagram.
- apps/kira-space/internal/filehandlers/filehandlers.go:1 (27 words): package doc.
- apps/kira-space/internal/apifiles/format.go:1 (34 words): package doc, file format.
- apps/kira-space/internal/tableref/tableref.go:1 (25 words): package doc.
- apps/kira-space/internal/connections/uri.go:128 (62 words): multi-step invariant, ambiguous-password heuristic.
- apps/kira-space/internal/postman/parse.go:1 (33 words): file doc, lenient-read grammar rule.
- apps/kira-space/internal/mobileweb/auth.go:17 (29 words): security model, why the device cookie has no __Host- prefix.
- apps/kira-space/internal/flows/dbmcpflow/mode_test.go:356 (28 words): machine-read Contract marker sentence rides the doc.

- apps/kira-space/internal/flows/apiflow/variables_matrix_test.go:17 (40 words): contract-marker sentence read by the UI spec, left as shipped.
- apps/kira-space/internal/bridge/openedfiles.go:90 (40 words): security model, why bound calls may resolve any path.

- apps/kira-space/internal/filetypes/filetypes.go:1 (52 words): package doc, extension vocabulary and exclusions.

- apps/kira-space/internal/apivars/transforms.go:36 (28 words): WHATWG forgiving-base64 grammar.

- apps/kira-space/internal/datagrip/errors.go:5 (33 words): reason enum, closed set.

- apps/kira-space/internal/grpcclient/errors.go:5 (33 words): error code ownership and non-OK status contract.

- apps/kira-space/internal/datagrip/errors.go:31 (26 words): nolint directive rides the doc group.

- apps/kira-space/internal/mcpauth/helperscript.go:21 (31 words): headersHelper script contract and mode.

- apps/kira-space/internal/flows/adeflow/foundlinks_test.go:123 links.yaml

- apps/kira-space/internal/ipcfixture/decode.go:52 decode.ts

- apps/kira-space/internal/flows/adeflow/statefile_test.go:15 state.yaml

## Cross-stream

## False positives
- apps/kira-space/internal/flows/adeflow/detailsautoupdate_test.go:99 state.yaml
- apps/kira-space/internal/flows/adeflow/gitexec_test.go:170 state.yaml
- apps/kira-space/internal/flows/adeflow/detailslinks_test.go:231 links.yaml
