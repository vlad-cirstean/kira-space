<script setup lang="ts">
import type { ExecToken } from '@shared/domain/dbmcp';
import { t } from '@theme/i18n';
import CopyIconButton from '@workbench/components/CopyIconButton.vue';
import { computed } from 'vue';
import ExecNote from './ExecNote.vue';
import ExecTokenText from './ExecTokenText.vue';
import { type OutsideNote, rawLines } from './execTokens';

// A command as shell-script lines: the backend marks where a line starts (one flag per line), each line but the
// last ends in a backslash, and the copy button writes copyText. A note sits in a column right of the lines (one left edge), on the line that holds its flag.
const props = withDefaults(
  defineProps<{
    tokens: readonly ExecToken[];
    copyText: string;
    prefix?: string;
    // Line index to the note on that line (`attachNotes`).
    notes?: ReadonlyMap<number, OutsideNote>;
  }>(),
  { prefix: 'exec-approval' },
);

const lines = computed(() => rawLines(props.tokens));
const annotated = computed(() => (props.notes?.size ?? 0) > 0);
</script>

<template>
  <div class="flex items-start gap-2 @container">
    <div
      class="grid min-w-0 flex-1 gap-x-3 font-data text-kira-md leading-normal"
      :class="
        annotated
          ? 'grid-cols-[minmax(0,max-content)_minmax(14rem,1fr)] @max-xl:grid-cols-[minmax(0,max-content)_auto]'
          : 'grid-cols-[minmax(0,1fr)]'
      "
    >
      <div
        v-for="(line, i) in lines"
        :key="i"
        class="col-span-full grid grid-cols-subgrid items-baseline justify-items-start"
        :data-testid="`${prefix}-line`"
      >
        <div
          class="min-w-0 whitespace-pre-wrap break-all -indent-4"
          :class="i === 0 ? 'pl-4' : 'pl-8'"
          :data-testid="`${prefix}-raw-line`"
        >
          <ExecTokenText :tokens="line" />
          <span v-if="i < lines.length - 1" class="text-syntax-meta">{{ ' \\' }}</span>
        </div>
        <ExecNote
          v-if="notes?.get(i)"
          :text="notes.get(i)?.text ?? ''"
          :tone="notes.get(i)?.tone ?? 'neutral'"
          :prefix="prefix"
        />
      </div>
    </div>
    <CopyIconButton
      :text="copyText"
      :label="t('common.copyCommand.label')"
      :data-testid="`${prefix}-raw-copy`"
    />
  </div>
</template>
