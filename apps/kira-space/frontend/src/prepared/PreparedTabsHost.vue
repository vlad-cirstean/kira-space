<script setup lang="ts">
import { useAutomationsModule } from '@workbench/automations/module';
import { compareNatural } from '@workbench/behaviour/match';
import { fireAndForget } from '@workbench/bridge/fireAndForget';
import { windowKey } from '@workbench/lib/window';
import { usePrompts } from '@workbench/prompts/promptsQueries';
import { usePromptGateStore } from '@workbench/state/promptGate';
import { computed, watch } from 'vue';
import { openPreparedItem } from './openPrepared';
import { useTakePrepared } from './preparedQueries';

// Headless: opens what an agent prepared (internal/prepared) in a tab of its module, once the user
// stops typing. A prompt carries metadata only; Go hands the text out once, so a second window or a
// repeat take finds nothing and opens nothing.
const automations = useAutomationsModule();
const gate = usePromptGateStore();
const { data } = usePrompts();
const take = useTakePrepared();

const pending = computed(() =>
  (data.value ?? [])
    .filter((p) => p.kind === 'prepared' && p.target === windowKey)
    .sort((a, b) => a.createdAt - b.createdAt || compareNatural(a.id, b.id)),
);
// A script tab needs the resolved default folder, known shortly after boot.
const ready = computed(() => !gate.typing && automations.defaultCwd() !== '');
const inFlight = new Set<string>();

watch(
  [pending, ready],
  ([list, go]) => {
    if (!go) return;
    for (const p of list) {
      if (inFlight.has(p.ref)) continue;
      inFlight.add(p.ref);
      // A not-found take means another window or an earlier take got it: nothing to open.
      fireAndForget(
        take
          .mutateAsync(p.ref)
          .then((item) => openPreparedItem(item, automations))
          .finally(() => inFlight.delete(p.ref)),
        'prepared',
      );
    }
  },
  { immediate: true },
);
</script>

<template
  ><slot /></template
>
