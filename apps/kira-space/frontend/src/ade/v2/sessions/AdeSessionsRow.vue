<script setup lang="ts">
import HighlightedText from '@theme/components/HighlightedText.vue';
import Spinner from '@theme/components/Spinner.vue';
import TooltipIconButton from '@theme/components/TooltipIconButton.vue';
import TruncatedText from '@theme/components/TruncatedText.vue';
import { CommandItem } from '@theme/components/ui/command';
import { Kbd } from '@theme/components/ui/kbd';
import { t } from '@theme/i18n';
import { rowActions, rowMeta } from '@theme/lib/rowVariants';
import { formatRelative } from '@workbench/behaviour/format';
import { splitMatches } from '@workbench/behaviour/match';
import { computed, useTemplateRef } from 'vue';
import AdeActivityIcon from '../AdeActivityIcon.vue';
import { activityLabel } from '../activity';
import { toolLabel } from '../details/timelineLine';
import AdeOpStatus from '../plan/AdeOpStatus.vue';
import { useAdeTakeOverStore } from '../state/adeTakeOver';
import { useSharedNow } from '../useSharedNow';
import AdeLastSaid from './AdeLastSaid.vue';
import type { SessionView } from './sessionView';
import { useMarkSeenOnView } from './useMarkSessionSeen';
import { useSessionMenu } from './useSessionMenu';

// Enter or click runs the primary action (open / Take over / Resume); More actions sit beside the
// option.
const props = defineProps<{
  view: SessionView;
  query: string;
  archived?: boolean;
  selected?: boolean;
}>();
const emit = defineEmits<{ primary: [] }>();

const takeOver = useAdeTakeOverStore();
const menu = useSessionMenu();
const now = useSharedNow();
const ago = computed(() => formatRelative(props.view.session.lastActiveAt, now.value.getTime()));
const moreBtn = useTemplateRef<{ $el: HTMLElement }>('moreBtn');

const id = computed(() => props.view.session.id);
const running = computed(() => props.view.session.state === 'running');
// A stopped session counts as viewed once its row is selected.
useMarkSeenOnView(
  () => props.view.session.id,
  () => props.view.session.unseen,
  () => !!props.selected && !running.value,
);
const pending = computed(() => takeOver.pending.has(id.value));
const warn = computed(() => running.value && props.view.kind === 'input');
const state = computed(() => activityLabel(props.view.kind));
const statusText = computed(() => {
  const { status = '', waitingOn } = props.view.session;
  return waitingOn
    ? t('common.dotPair.label', {
        first: status,
        second: t('space.ade.status.waitingOnWhat.label', { what: waitingOn }),
      })
    : status;
});
const where = computed(() => props.view.branch || t('space.ade.needs.scope.spec.label'));
const hint = computed(() => {
  if (running.value) return t('common.action.open.label');
  if (!props.archived) return t('common.action.takeOver.label');
  return props.view.session.agentSessionId ? t('common.action.resume.label') : '';
});

const marks = (text: string) => splitMatches(text, props.query);

function onSelect(ev: Event): void {
  ev.preventDefault();
  emit('primary');
}
function onContext(ev: MouseEvent): void {
  menu.open(ev, props.view, { archived: props.archived });
}
function openMenu(el?: Element): void {
  const anchor = el ?? moreBtn.value?.$el;
  if (anchor) menu.openFor(anchor, props.view, { archived: props.archived });
}
defineExpose({ openMenu });
</script>

<template>
  <div class="group relative">
    <CommandItem
      :value="id"
      class="peer/item group/row items-start gap-0.5 py-1 pr-16"
      data-testid="ade-sessions-row"
      :data-session-id="id"
      :data-selected="selected || undefined"
      @select="onSelect"
      @contextmenu="onContext"
    >
      <span class="flex min-w-0 flex-1 flex-col gap-0.5"
        ><span class="flex min-w-0 items-center gap-1.5">
          <AdeActivityIcon :kind="view.kind" bare />
          <span class="min-w-0 flex-1 truncate font-data"
            ><HighlightedText :parts="marks(view.tabName)" /></span
          >
          <span class="shrink-0" :class="rowMeta">{{ ago }}</span>
        </span>
        <span class="flex min-w-0 items-center gap-1.5" :class="rowMeta">
          <span
            class="shrink-0"
            :class="warn && 'text-warn'"
            data-testid="ade-sessions-row-state"
            >{{
              state
            }}</span
          >
          <span class="min-w-0 truncate"
            ><HighlightedText :parts="marks(where)" />
            · <HighlightedText :parts="marks(view.shortId)" /></span
          >
          <span
            v-if="view.session.status"
            class="flex min-w-0 text-fg"
            data-testid="ade-session-status"
            ><TruncatedText :text="statusText" /></span
          >
          <span
            v-if="view.session.lastTool"
            class="min-w-0 truncate"
            data-testid="ade-session-last-tool"
            >{{
              t('space.ade.sessionList.lastTool.label', { tool: toolLabel(view.session.lastTool) })
            }}</span
          >
          <AdeOpStatus :session-id="id" />
          <Spinner v-if="pending" :size="12" label="" />
          <Kbd
            v-else-if="hint"
            class="ml-auto hidden group-data-highlighted/row:inline-flex"
            data-testid="ade-sessions-row-hint"
            >{{
              hint
            }}</Kbd
          >
        </span>
        <AdeLastSaid :session="view.session" testid="ade-session-last-said" /></span
      >
    </CommandItem>
    <span
      class="absolute right-1.5 top-1 flex items-center gap-0.5 peer-data-highlighted/item:opacity-100"
      :class="rowActions"
    >
      <TooltipIconButton
        ref="moreBtn"
        icon="ellipsis"
        :label="t('common.moreActions.tooltip')"
        tabindex="-1"
        data-testid="ade-sessions-row-more"
        :data-session-id="id"
        @click="openMenu()"
      />
    </span>
  </div>
</template>
