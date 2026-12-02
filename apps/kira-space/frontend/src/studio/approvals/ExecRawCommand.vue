<script setup lang="ts">
import type { ExecView } from '@shared/domain/dbmcp';
import SectionHeading from '@theme/components/SectionHeading.vue';
import { Collapsible, CollapsibleContent } from '@theme/components/ui/collapsible';
import { t } from '@theme/i18n';
import { ref } from 'vue';
import ExecRawLines from './ExecRawLines.vue';

// The exact command, collapsed: the fields above it are complete, so the raw text is for checking it against a
// terminal. The lines and the copy button are ExecRawLines; copy writes the one-line command as shown.
withDefaults(defineProps<{ view: ExecView; prefix?: string }>(), {
  prefix: 'exec-approval',
});

const open = ref(false);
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
      <div :data-testid="`${prefix}-raw`">
        <ExecRawLines :tokens="view.tokens" :copy-text="view.raw" :prefix="prefix" />
      </div>
    </CollapsibleContent>
  </Collapsible>
</template>
