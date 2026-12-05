
## Recall-first overlay (P808)

This overlay changes two rules and nothing else.

- When unsure whether a symbol is generic, mark it `generic: true`. A false generic costs one
  downstream look; a miss loses a duplicate cluster.
- Read every `Test*` body in full before labelling it. Never judge a test from its name or its
  first lines.
- Every other rule above is unchanged.
- Do not commit anything, whatever a step above says. Write only `{{outPath}}`; the orchestrator
  commits.
