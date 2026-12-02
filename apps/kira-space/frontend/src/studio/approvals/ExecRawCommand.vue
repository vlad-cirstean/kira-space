<script setup lang="ts">
import type { ExecView } from '@shared/domain/dbmcp';
import SectionHeading from '@theme/components/SectionHeading.vue';
import { Collapsible, CollapsibleContent } from '@theme/components/ui/collapsible';
import { t } from '@theme/i18n';
import CopyIconButton from '@workbench/components/CopyIconButton.vue';
import { computed, ref } from 'vue';
import ExecTokenText from './ExecTokenText.vue';
import { rawLines } from './execTokens';

// The exact command, collapsed: the fields above it are complete, so the raw text is for checking it against a
// terminal. It reads like a shell script: the backend marks where a line starts (one flag per line), each line
// but the last ends in a backslash, and the copy button copies the one-line command as shown.
const props = withDefaults(defineProps<{ view: ExecView; prefix?: string }>(), {
  prefix: 'exec-approval',
});

const open = ref(false);
const lines = computed(() => rawLines(props.view.tokens));
</script>

<template>
  <Collapsible v-model:open="open" class="flex flex-col gap-1">
    <SectionHeading
      flush
      collapsible
      :expanded="open"
      :label="t('studio.dbMcp.approval.exec.raw.label')"
      :data-testid="`${prefix}-raw-toggle`"
      @toggle="open = !open"
    />
    <CollapsibleContent>
      <div class="flex items-start gap-2">
        <div
          class="min-w-0 flex-1 font-data text-kira-md leading-normal"
          :data-testid="`${prefix}-raw`"
        >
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
          :text="view.raw"
          :label="t('common.copyCommand.label')"
          :data-testid="`${prefix}-raw-copy`"
        />
      </div>
    </CollapsibleContent>
  </Collapsible>
</template>
