package adeflow_test

import ()

// readable file and step names. Contract ade-readable-names: tests/ui/ade-readable-names.spec.ts
// reads these.
const rnScenario = "ade-readable-names"

const rnWorkflow = "id: wf\nname: Flow\nsteps:\n" +
	"  - step: new-step\n" +
	"  - id: check\n    name: Check\n    kind: agent\n    runs_on: each repo\n    timeout: 1m\n    prompt: check\n" +
	"    results:\n      - id: done\n        ok: true\n      - id: failed\n        ok: false\n        next: new-step\n"

const rnAgentFlow = "id: new-workflow\nname: New workflow\nsteps:\n" +
	"  - id: implement\n    name: Implement\n    kind: agent\n    runs_on: each repo\n    timeout: 1m\n    prompt: work on {branch} in {repo}\n"
