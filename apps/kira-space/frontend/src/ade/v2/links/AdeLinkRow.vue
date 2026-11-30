<script setup lang="ts">
import TruncatedText from '@theme/components/TruncatedText.vue';
import { t } from '@theme/i18n';
import { rowVariants } from '@theme/lib/rowVariants';
import { TONE_TEXT } from '@theme/lib/statusTone';
import { cn } from '@theme/lib/utils';
import { computed } from 'vue';
import { artifactStatusLabel } from '../artifacts/status';
import { THEME_TONE } from '../tones';
import type { LinkItem } from './linkGroups';

// One link as a two-line row: primary text and (main links only) its state, then the host and a secondary
// ref. The host shows on every row so a click's destination is never a guess. A popover anchor or
// roving-focus item merges onto the button root.
const props = withDefaults(defineProps<{ item: LinkItem; as?: 'button' | 'span' }>(), {
  as: 'button',
});

const main = computed(() => props.item.tier === 'main');
const state = computed(() =>
  main.value && props.item.status ? artifactStatusLabel(props.item.status) : '',
);
const host = computed(() =>
  props.item.face.hostKind === 'jira' ? t('common.product.jira.label') : props.item.face.host,
);
const aria = computed(() => {
  const face = props.item.face;
  const parts = [
    host.value
      ? t('common.commaPair.label', { first: face.primary, second: host.value })
      : face.primary,
  ];
  if (state.value) parts.push(state.value);
  if (!main.value) parts.push(t('space.ade.links.row.related.aria'));
  return parts.join(' · ');
});
</script>

<template>
  <component
    :is="as"
    :type="as === 'button' ? 'button' : undefined"
    :aria-label="aria"
    :class="
      cn(
        rowVariants({ layout: 'double', muted: !main }),
        'w-full min-w-0 break-inside-avoid [-webkit-column-break-inside:avoid] flex-col items-stretch gap-0 rounded-kira-sm px-2 text-left data-[state=open]:ring-1 data-[state=open]:ring-select-edge',
      )
    "
    data-testid="ade-links-row"
    :data-tier="item.tier"
    :data-category="item.category"
    :data-origin="item.origin"
    :data-kind="item.kind"
    :data-mono="item.face.mono"
    :data-url="item.url"
    :data-key="item.key"
  >
    <span class="flex min-w-0 items-baseline justify-between gap-2 text-kira-md">
      <span
        :class="
          cn(
            'flex min-w-0',
            main ? 'text-fg' : 'text-muted-foreground',
            item.face.mono && 'font-data',
          )
        "
        data-testid="ade-links-row-primary"
        ><TruncatedText :text="item.face.primary" /></span
      >
      <span
        v-if="state && item.tone"
        :class="cn('shrink-0 text-kira-sm', TONE_TEXT[THEME_TONE[item.tone]])"
        data-testid="ade-links-row-state"
        >{{
          state
        }}</span
      >
    </span>
    <span
      class="flex min-h-4 min-w-0 items-baseline justify-between gap-2 text-kira-sm text-subtle"
    >
      <span
        :class="
          cn(
            'flex min-w-0',
            item.face.hostKind !== 'repo' && item.face.hostKind !== 'jira' && 'font-data',
          )
        "
        data-testid="ade-links-row-host"
        :data-host-kind="item.face.hostKind"
        ><TruncatedText :text="host" /></span
      >
      <span
        v-if="item.face.secondary"
        class="shrink-0 font-data"
        data-testid="ade-links-row-secondary"
        >{{
          item.face.secondary
        }}</span
      >
    </span>
  </component>
</template>
