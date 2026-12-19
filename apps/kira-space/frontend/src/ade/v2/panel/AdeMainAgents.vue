<script setup lang="ts">
import SectionHeading from '@theme/components/SectionHeading.vue';
import { Button } from '@theme/components/ui/button';
import { t } from '@theme/i18n';
import { formatRelative } from '@workbench/behaviour/format';
import { computed } from 'vue';
import AdeLastSaid from '../sessions/AdeLastSaid.vue';
import AdeSessionHead from '../sessions/AdeSessionHead.vue';
import { byRecent } from '../sessions/sessionView';
import { useSessionViews } from '../sessions/useSessionViews';
import { useAdeBoardUiStore } from '../state/adeBoardUi';
import { useSharedNow } from '../useSharedNow';

// The task's own agent sessions with what each said last: running first, then stopped, newest
// first, capped; the rest is one click away in the Sessions tab.
const props = defineProps<{ taskId: string }>();

const LIMIT = 5;
const ui = useAdeBoardUiStore();
const now = useSharedNow();
const { sessions, view } = useSessionViews();

const own = computed(() => {
  const mine = sessions.value.filter((s) => s.taskId === props.taskId && s.purpose !== 'review');
  const running = mine.filter((s) => s.state === 'running').sort(byRecent);
  const stopped = mine.filter((s) => s.state !== 'running').sort(byRecent);
  return [...running, ...stopped];
});
const rows = computed(() => own.value.slice(0, LIMIT).map(view));
const ago = (at: number) => formatRelative(at, now.value.getTime());
</script>

<template>
  <div v-if="own.length" class="flex flex-col gap-1">
    <SectionHeading flush :label="t('space.common.sessions.label')" />
    <ul class="m-0 flex list-none flex-col gap-0.5 p-0" data-testid="ade-main-sessions">
      <li
        v-for="v in rows"
        :key="v.session.id"
        data-testid="ade-main-session"
        :data-session-id="v.session.id"
      >
        <Button
          variant="toolbar"
          size="inline"
          class="w-full min-w-0 flex-col items-stretch gap-0.5 whitespace-normal px-1.5 py-1 text-left font-normal text-fg"
          :aria-label="
            t('common.commaPair.label', {
              first: v.tabName,
              second: ago(v.session.lastMessageAt || v.session.lastActiveAt),
            })
          "
          :aria-describedby="`ade-main-said-${v.session.id}`"
          @click="ui.openSession({ taskId, sessionId: v.session.id })"
        >
          <AdeSessionHead
            :kind="v.kind"
            :name="v.tabName"
            :ago="ago(v.session.lastMessageAt || v.session.lastActiveAt)"
          />
          <AdeLastSaid
            :id="`ade-main-said-${v.session.id}`"
            :session="v.session"
            empty
            testid="ade-main-last-said"
          />
        </Button>
      </li>
    </ul>
    <Button
      v-if="own.length > LIMIT"
      variant="link"
      size="inline"
      class="self-start px-1.5 text-kira-sm"
      data-testid="ade-main-sessions-all"
      @click="ui.openSessions(taskId)"
    >
      {{ t('space.ade.sessionList.showAll.label', { count: own.length }) }}
    </Button>
  </div>
</template>
