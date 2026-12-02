<script setup lang="ts">
import type { ExecView } from '@shared/domain/dbmcp';
import CodiconIcon from '@theme/CodiconIcon.vue';
import { Button } from '@theme/components/ui/button';
import {
  Collapsible,
  CollapsibleContent,
  CollapsibleTrigger,
} from '@theme/components/ui/collapsible';
import { t } from '@theme/i18n';
import { ref } from 'vue';
import ExecRawLines from './ExecRawLines.vue';

// The exact command, collapsed: the fields above it are complete, so the raw text is for checking it against a
// terminal. The lines and the copy button are ExecRawLines; copy writes the one-line command as shown. The
// toggle looks like the card's Details toggle.
withDefaults(defineProps<{ view: ExecView; prefix?: string }>(), {
  prefix: 'exec-approval',
});

const open = ref(false);
</script>

<template>
  <Collapsible v-model:open="open" class="flex flex-col gap-1">
    <CollapsibleTrigger as-child>
      <Button
        variant="link-meta"
        size="inline"
        class="gap-1 self-start"
        :data-testid="`${prefix}-raw-toggle`"
      >
        <CodiconIcon :name="open ? 'chevron-down' : 'chevron-right'" :size="12" />
        {{ t('studio.dbMcp.approval.exec.raw.label') }}
      </Button>
    </CollapsibleTrigger>
    <CollapsibleContent>
      <div :data-testid="`${prefix}-raw`">
        <ExecRawLines :tokens="view.tokens" :copy-text="view.raw" :prefix="prefix" />
      </div>
    </CollapsibleContent>
  </Collapsible>
</template>
