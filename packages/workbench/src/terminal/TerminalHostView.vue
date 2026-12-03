<script setup lang="ts">
import InlineState from '@theme/components/InlineState.vue';
// The app's view is a thin wrapper passing its stores as `deps` and a default slot before the
// terminal host. Types live in terminalHost.ts, re-exported here.
import { ref } from 'vue';
import type { TerminalHostDeps, TerminalHostTabState } from './terminalHost';
import { useTerminalMount } from './useTerminalMount';

export type { TerminalHostDeps, TerminalHostTabState } from './terminalHost';

const props = defineProps<{
  tab: { id: string; state: TerminalHostTabState };
  deps: TerminalHostDeps;
  /** A caller-supplied result block (the "outcome" slot) replaces the plain exit footer. */
  hideFooter?: boolean;
}>();

const container = ref<HTMLElement | null>(null);
const { session, footerText, focusTerminal } = useTerminalMount({
  tabId: props.tab.id,
  tabState: props.tab.state,
  container,
  rendererDeps: props.deps.rendererDeps,
  terminalSession: props.deps.terminalSession,
  openTerminalSession: props.deps.openTerminalSession,
  resizeTerminal: props.deps.resizeTerminal,
});
defineExpose({ focusTerminal });
</script>

<template>
  <div class="flex flex-col h-full bg-chrome p-1">
    <slot />
    <div ref="container" class="flex-1 min-h-0" data-testid="repo-terminal-host" />
    <slot name="outcome" />
    <InlineState
      v-if="!hideFooter && session?.status === 'failed'"
      kind="error"
      class="shrink-0 bg-chrome"
      data-testid="repo-terminal-footer"
    >
      {{ footerText }}
    </InlineState>
    <div
      v-else-if="!hideFooter && session?.status === 'exited'"
      class="shrink-0 text-kira-sm bg-chrome py-0.5 px-1 text-muted-foreground"
      data-testid="repo-terminal-footer"
    >
      {{ footerText }}
    </div>
  </div>
</template>
