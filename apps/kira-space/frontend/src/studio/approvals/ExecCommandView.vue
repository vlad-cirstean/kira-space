<script setup lang="ts">
import type { ExecToken, ExecView } from '@shared/domain/dbmcp';
import { t } from '@theme/i18n';
import { computed } from 'vue';
import { commandLines } from './execCommand';

// A shell command as the card shows it. `lines`: the head, one line per flag grouped by role (target,
// behaviour, output), the tail, each ending in a continuation, a consequence note beside its flag.
// `inline`: the one-line command in argv order. Every token paints with the theme syntax colours.
const props = defineProps<{ view: ExecView; layout: 'lines' | 'inline'; testid: string }>();

// The SQL, JSON and URL cards paint with the same theme syntax tokens.
const TOKEN_CLASS: Record<Exclude<ExecToken['kind'], 'body'>, string> = {
  bin: 'font-semibold text-fg',
  verb: 'font-semibold text-syntax-keyword',
  arg: 'text-fg',
  path: 'text-syntax-function',
  flag: 'text-syntax-property',
  value: 'text-syntax-string',
  var: 'text-var-resolved',
  masked: 'text-muted-foreground',
  sep: 'text-syntax-meta',
  cmd: 'text-fg',
};

const classOf = (tk: ExecToken): string =>
  tk.kind === 'body' ? 'whitespace-pre-wrap text-syntax-string' : TOKEN_CLASS[tk.kind];

const lines = computed(() => commandLines(props.view.tokens));
const roleLabel = {
  target: () => t('studio.dbMcp.approval.exec.targetFlags.label'),
  behaviour: () => t('studio.dbMcp.approval.exec.behaviourFlags.label'),
  output: () => t('studio.dbMcp.approval.exec.outputFlags.label'),
};
const runs = computed(() => {
  const out: { role: keyof typeof roleLabel; groups: typeof lines.value.groups }[] = [];
  for (const g of lines.value.groups) {
    const last = out[out.length - 1];
    if (last?.role === g.role) last.groups.push(g);
    else out.push({ role: g.role, groups: [g] });
  }
  return out;
});
// Each line but the last ends in a continuation.
const afterHead = computed(() => lines.value.groups.length > 0 || lines.value.tail.length > 0);
const lastGroup = computed(() => lines.value.groups[lines.value.groups.length - 1]);
</script>

<template>
  <div
    v-if="layout === 'inline'"
    class="break-all font-data text-kira-md leading-normal"
    :data-testid="testid"
  >
    <template v-for="(tk, i) in view.tokens" :key="i"
      ><template v-if="i > 0 && !tk.join">{{ ' ' }}</template
      ><span :class="classOf(tk)" :data-token="tk.kind">{{ tk.text }}</span></template
    >
  </div>
  <div v-else class="@container font-data text-kira-md leading-normal" :data-testid="testid">
    <div class="break-all" :data-testid="`${testid}-head`">
      <template v-for="(tk, i) in lines.head" :key="i"
        ><template v-if="i > 0 && !tk.join">{{ ' ' }}</template
        ><span :class="classOf(tk)" :data-token="tk.kind">{{ tk.text }}</span></template
      ><span v-if="afterHead" class="text-syntax-meta" data-token="continuation">{{ ' \\' }}</span>
    </div>
    <fieldset
      v-for="(run, r) in runs"
      :key="r"
      :aria-label="roleLabel[run.role]()"
      :data-role="run.role"
      class="m-0 min-w-0 border-0 p-0"
      :class="r > 0 && 'mt-1'"
    >
      <div
        v-for="g in run.groups"
        :key="g.group"
        class="grid grid-cols-1 gap-x-4 @md:grid-cols-[minmax(0,1fr)_minmax(0,22rem)]"
        :data-testid="`${testid}-flag`"
        :data-flag="g.tokens.find((tk) => tk.kind === 'flag')?.flag"
        :data-role="g.role"
      >
        <div class="break-all pl-4">
          <template v-for="(tk, i) in g.tokens" :key="i"
            ><template v-if="i > 0 && !tk.join">{{ ' ' }}</template
            ><span :class="classOf(tk)" :data-token="tk.kind">{{ tk.text }}</span></template
          ><span
            v-if="g !== lastGroup || lines.tail.length > 0"
            class="text-syntax-meta"
            data-token="continuation"
            >{{
              ' \\'
            }}</span
          >
        </div>
        <div
          v-if="g.note"
          class="select-none pl-4 text-kira-sm leading-normal text-muted-foreground @md:pl-0"
          :data-testid="`${testid}-note`"
        >
          {{ g.note }}
        </div>
      </div>
    </fieldset>
    <div v-if="lines.tail.length" class="break-all pl-4" :data-testid="`${testid}-tail`">
      <template v-for="(tk, i) in lines.tail" :key="i"
        ><template v-if="i > 0 && !tk.join">{{ ' ' }}</template
        ><span :class="classOf(tk)" :data-token="tk.kind">{{ tk.text }}</span></template
      >
    </div>
  </div>
</template>
