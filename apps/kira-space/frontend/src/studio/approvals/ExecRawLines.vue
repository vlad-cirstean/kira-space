<script setup lang="ts">
import type { ExecToken } from '@shared/domain/dbmcp';
import { t } from '@theme/i18n';
import CopyIconButton from '@workbench/components/CopyIconButton.vue';
import { computed } from 'vue';
import ExecTokenText from './ExecTokenText.vue';
import { rawLines } from './execTokens';

// A command as shell-script lines: the backend marks where a line starts (one flag per line), each line but the
// last ends in a backslash, and the copy button writes copyText.
const props = withDefaults(
  defineProps<{ tokens: readonly ExecToken[]; copyText: string; prefix?: string }>(),
  { prefix: 'exec-approval' },
);

const lines = computed(() => rawLines(props.tokens));
</script>

<template>
  <div class="flex items-start gap-2">
    <div class="min-w-0 flex-1 font-data text-kira-md leading-normal">
      <div
        v-for="(line, i) in lines"
        :key="i"
        class="whitespace-pre-wrap break-all -indent-4"
        :class="i === 0 ? 'pl-4' : 'pl-8'"
        :data-testid="`${prefix}-raw-line`"
      >
        <ExecTokenText :tokens="line" />
        <span v-if="i < lines.length - 1" class="text-syntax-meta">{{ ' \\' }}</span>
      </div>
    </div>
    <CopyIconButton
      :text="copyText"
      :label="t('common.copyCommand.label')"
      :data-testid="`${prefix}-raw-copy`"
    />
  </div>
</template>
