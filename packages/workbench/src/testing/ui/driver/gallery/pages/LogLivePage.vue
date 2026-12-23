<script setup lang="ts">
import LogLines from '@workbench/components/LogLines.vue';
import { ref } from 'vue';

// A log that grows by a click: the follow-tail rule needs lines arriving, which the static pages
// have none of. The GPUI twin is the test host's `gallery-log-live` view.
const FIRST = 60;
// The second log starts empty and takes this many lines at once; its last is wider than the log.
const BATCH = 200;
const batch = ref<{ id: number; stream: string; text: string }[]>([]);
function load(): void {
  batch.value = Array.from({ length: BATCH }, (_, i) => ({
    id: i,
    stream: 'stdout',
    text: i + 1 === BATCH ? `batch ${i} ${'wide '.repeat(60)}` : `batch ${i}`,
  }));
}
const lines = ref(
  Array.from({ length: FIRST }, (_, i) => ({ id: i, stream: 'stdout', text: `line ${i}` })),
);
function append(): void {
  lines.value = [
    ...lines.value,
    { id: lines.value.length, stream: 'stdout', text: `line ${lines.value.length}` },
  ];
}
</script>

<template>
  <div class="flex flex-col gap-2 bg-bg p-3 text-fg">
    <button type="button" data-testid="log-live-append" @click="append">Append</button>
    <div :style="{ height: '140px', width: '520px' }">
      <LogLines testid="log-live" :lines="lines" max-height="140px" />
    </div>
    <div>{{ lines.length }} lines</div>
    <button type="button" data-testid="log-batch-load" @click="load">Load</button>
    <div :style="{ height: '140px', width: '520px' }">
      <LogLines testid="log-batch" :lines="batch" max-height="140px" />
    </div>
  </div>
</template>
