<script setup lang="ts">
import type { ExecView } from '@shared/domain/dbmcp';
import SectionHeading from '@theme/components/SectionHeading.vue';
import { Collapsible, CollapsibleContent } from '@theme/components/ui/collapsible';
import { t } from '@theme/i18n';
import { ref } from 'vue';
import ExecCommandView from './ExecCommandView.vue';

// The exact one-line command, collapsed: the formatted view above it is complete, so the raw text is for
// checking it against a terminal.
defineProps<{ view: ExecView }>();

const open = ref(false);
</script>

<template>
  <Collapsible v-model:open="open" class="flex flex-col gap-1">
    <SectionHeading
      flush
      collapsible
      :expanded="open"
      :label="t('studio.dbMcp.approval.exec.raw.label')"
      data-testid="exec-approval-raw-toggle"
      @toggle="open = !open"
    />
    <CollapsibleContent>
      <ExecCommandView :view="view" layout="inline" testid="exec-approval-raw" />
    </CollapsibleContent>
  </Collapsible>
</template>
