<script setup lang="ts">
import { t } from '@theme/i18n';
import { rowMeta } from '@theme/lib/rowVariants';
import { computed } from 'vue';
import type { Session } from '../wire';

// The agent's newest reply as plain text, always two lines tall: clamped, and empty reserves
// the space. A span: it sits inside buttons. `empty` shows a muted placeholder for a running
// session that has not replied yet.
const props = defineProps<{
  session: Pick<Session, 'state' | 'lastMessage' | 'lastMessageSub'>;
  testid: string;
  empty?: boolean;
}>();

const text = computed(() => props.session.lastMessage ?? '');
const waiting = computed(() => !text.value && props.empty && props.session.state === 'running');
const label = computed(() =>
  props.session.lastMessageSub
    ? t('space.ade.sessionList.lastSaidSub.label')
    : t('space.ade.sessionList.lastSaid.label'),
);
</script>

<template>
  <span
    class="m-0 min-w-0 min-h-[2.75em] whitespace-normal break-words text-kira-sm leading-snug line-clamp-2"
    :data-testid="testid"
    :data-sub="(text && session.lastMessageSub) || undefined"
    :data-empty="(!text && !waiting) || undefined"
    :aria-hidden="(!text && !waiting) || undefined"
  >
    <template v-if="text"
      ><span class="text-muted-foreground">{{ label }}</span>
      <span class="text-fg">{{ text }}</span></template
    >
    <span v-else-if="waiting" :class="rowMeta">{{ t('space.ade.sessionList.noReply.label') }}</span>
  </span>
</template>
