<script setup lang="ts">
import CodeBlock from '@theme/components/CodeBlock.vue';
import { Button } from '@theme/components/ui/button';
import {
  Tooltip,
  TooltipContent,
  TooltipDisabledTrigger,
  TooltipTrigger,
} from '@theme/components/ui/tooltip';
import { t } from '@theme/i18n';
import { useWindowFocus } from '@vueuse/core';
import { onMounted, ref, watch } from 'vue';
import { useCopy } from '../behaviour/clipboard';
import { loadTerminalRenderer } from './terminalRendererLoader';

// The script an agent prepared, above its terminal. Text only: Copy and Insert hand it to the user;
// Insert pastes at the prompt without Enter, and only when the shell took bracketed paste.
const props = defineProps<{ tabId: string; text: string }>();
const emit = defineEmits<{ dismiss: [] }>();

const { copy, copied } = useCopy();
const canInsert = ref(false);

async function recheck(): Promise<void> {
  canInsert.value = (await loadTerminalRenderer()).canPasteIntoTerminal(props.tabId);
}
async function insert(): Promise<void> {
  const renderer = await loadTerminalRenderer();
  if (!renderer.pasteIntoTerminal(props.tabId, props.text)) await recheck();
}

// The shell sets bracketed paste once its prompt is up: look again on mount, on window focus and
// when the pointer reaches the bar.
onMounted(recheck);
const focused = useWindowFocus();
watch(focused, (f) => {
  if (f) void recheck();
});
</script>

<template>
  <div
    class="flex shrink-0 flex-col gap-1 border-b border-border bg-chrome px-1 pb-1"
    data-testid="prepared-script-bar"
    @pointerenter="recheck"
  >
    <div class="flex items-center gap-1">
      <span class="grow truncate text-kira-sm text-muted-foreground">{{
        t('workbench.terminal.prepared.heading.label')
      }}</span>
      <Button variant="dialog" size="kira" data-testid="prepared-script-copy" @click="copy(text)">
        {{ copied ? t('common.copy.copied.announce') : t('common.action.copy.label') }}
      </Button>
      <Tooltip :disabled="canInsert">
        <TooltipTrigger as-child>
          <TooltipDisabledTrigger :disabled="!canInsert">
            <Button
              variant="dialog"
              size="kira"
              :disabled="!canInsert"
              data-testid="prepared-script-insert"
              @click="insert"
            >
              {{ t('workbench.terminal.prepared.insert.label') }}
            </Button>
          </TooltipDisabledTrigger>
        </TooltipTrigger>
        <TooltipContent>{{
          t('workbench.terminal.prepared.insertUnavailable.tooltip')
        }}</TooltipContent>
      </Tooltip>
      <Button
        variant="dialog"
        size="kira"
        data-testid="prepared-script-dismiss"
        @click="emit('dismiss')"
      >
        {{ t('common.action.dismiss.label') }}
      </Button>
    </div>
    <CodeBlock class="max-h-48 overflow-auto" data-testid="prepared-script-text">{{
      text
    }}</CodeBlock>
  </div>
</template>
