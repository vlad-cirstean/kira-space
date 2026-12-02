<script setup lang="ts">
import type { ExecView } from '@shared/domain/dbmcp';
import SectionHeading from '@theme/components/SectionHeading.vue';
import { Collapsible, CollapsibleContent } from '@theme/components/ui/collapsible';
import { t } from '@theme/i18n';
import { ref } from 'vue';
import { tokenClass } from './execTokens';

// The exact one-line command, collapsed: the fields above it are complete, so the raw text is for checking it
// against a terminal. Every token paints with the theme syntax colours.
withDefaults(defineProps<{ view: ExecView; prefix?: string }>(), { prefix: 'exec-approval' });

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
      <div class="break-all font-data text-kira-md leading-normal" :data-testid="`${prefix}-raw`">
        <template v-for="(tk, i) in view.tokens" :key="i"
          ><template v-if="i > 0 && !tk.join">{{ ' ' }}</template
          ><span :class="tokenClass(tk)" :data-token="tk.kind">{{ tk.text }}</span></template
        >
      </div>
    </CollapsibleContent>
  </Collapsible>
</template>
