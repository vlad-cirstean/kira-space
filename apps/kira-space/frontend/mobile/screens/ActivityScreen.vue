<script setup lang="ts">
import InlineState from '@theme/components/InlineState.vue';
import StatusDot from '@theme/components/StatusDot.vue';
import { Alert } from '@theme/components/ui/alert';
import { formatRelative } from '@theme/format';
import { type MessageKey, t } from '@theme/i18n';
import QueryState from '@workbench/components/QueryState.vue';
import RelativeTime from '@workbench/components/RelativeTime.vue';
import { computed } from 'vue';
import { type ConnectionStatus, connectionStatus, lastFrameAt } from '../api/events';
import PhoneListRow from '../components/PhoneListRow.vue';
import PhoneRunRow from '../components/PhoneRunRow.vue';
import PhoneSection from '../components/PhoneSection.vue';
import { usePhoneBoard } from '../state/usePhoneBoard';
import { useComputer, usePhoneRuns } from '../state/usePhoneStatus';

const { model, nowMs, repoLabel } = usePhoneBoard();
const runsQuery = usePhoneRuns();
const computer = useComputer();

const FINISHED_RUNS = 10;
const runs = computed(() => {
  const all = runsQuery.data.value ?? [];
  return [
    ...all.filter((r) => r.state === 'running'),
    ...all.filter((r) => r.state !== 'running').slice(0, FINISHED_RUNS),
  ];
});

const CONNECTION: Record<ConnectionStatus, { key: MessageKey; tone: 'ok' | 'warn' | 'error' }> = {
  live: { key: 'mobile.terminal.status.live.status', tone: 'ok' },
  reconnecting: { key: 'mobile.terminal.status.reconnecting.status', tone: 'warn' },
  offline: { key: 'mobile.activity.computer.connection.offline.status', tone: 'error' },
};
const DOCKER_REASON: Record<string, MessageKey> = {
  'not-installed': 'docker.unavailable.notInstalled.title',
  'daemon-down': 'docker.unavailable.daemonDown.title',
  'permission-denied': 'docker.unavailable.permissionDenied.title',
  unreachable: 'docker.unavailable.unreachable.title',
  tls: 'docker.unavailable.tls.title',
  error: 'docker.unavailable.error.title',
};
const docker = computed(() => {
  const d = computer.data.value?.docker;
  if (!d) return null;
  if (d.state === 'ok')
    return {
      ok: true,
      text: t('mobile.activity.computer.docker.counts.label', {
        running: d.running,
        stopped: d.stopped,
      }),
    };
  return {
    ok: false,
    text: t(DOCKER_REASON[d.reason] ?? 'docker.unavailable.error.title'),
  };
});
const fetchedText = (at: number | null): string =>
  at === null
    ? t('space.settings.configSync.neverFetched.status')
    : t('mobile.activity.repos.fetched.label', { ago: formatRelative(at, nowMs.value) });
</script>

<template>
  <section class="flex flex-col" data-testid="activity-screen">
    <PhoneSection :label="t('common.scriptRuns.label')">
      <QueryState :query="runsQuery" :is-empty="() => false" variant="inline">
        <template #error>
          <Alert variant="error" strip data-testid="activity-runs-error">{{
            t('mobile.activity.runs.loadError.error')
          }}</Alert>
        </template>
        <InlineState
          v-if="!runs.length"
          kind="empty"
          class="px-3"
          data-testid="activity-runs-empty"
          >{{
            t('mobile.activity.runs.empty')
          }}</InlineState
        >
        <ul v-else class="m-0 flex list-none flex-col p-0" data-testid="activity-runs">
          <PhoneRunRow v-for="run in runs" :key="run.id" :run="run" />
        </ul>
      </QueryState>
    </PhoneSection>

    <PhoneSection :label="t('mobile.activity.computer.title')">
      <ul class="m-0 flex list-none flex-col p-0" data-testid="activity-computer">
        <PhoneListRow inline>
          <span class="flex-1">{{ t('common.field.connection.label') }}</span>
          <StatusDot :tone="CONNECTION[connectionStatus].tone" />
          <span data-testid="activity-connection">{{ t(CONNECTION[connectionStatus].key) }}</span>
          <span
            v-if="connectionStatus !== 'live' && lastFrameAt !== null"
            class="text-kira-sm text-subtle"
            >{{ t('mobile.shell.updated.label') }} <RelativeTime :at="lastFrameAt" /></span
          >
        </PhoneListRow>
        <PhoneListRow
          v-if="docker"
          inline
          data-testid="activity-docker"
          :data-state="docker.ok ? 'ok' : 'unavailable'"
        >
          <span class="flex-1">{{ t('common.product.docker.label') }}</span>
          <StatusDot :tone="docker.ok ? 'ok' : 'error'" />
          <span>{{ docker.text }}</span>
        </PhoneListRow>
        <PhoneListRow
          v-for="repo in model?.repoStates ?? []"
          :key="repo.codeRepoId"
          inline
          data-testid="activity-repo"
        >
          <span class="min-w-0 flex-1 truncate">{{ repoLabel(repo.codeRepoId) }}</span>
          <span class="text-kira-sm text-subtle">{{
            repo.updating
              ? t('mobile.activity.repos.updating.status')
              : fetchedText(repo.lastFetchAt)
          }}</span>
        </PhoneListRow>
      </ul>
    </PhoneSection>
  </section>
</template>
