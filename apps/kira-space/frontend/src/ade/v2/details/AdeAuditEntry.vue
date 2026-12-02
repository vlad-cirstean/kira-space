<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import ClampedContent from '@theme/components/ClampedContent.vue';
import InlineState from '@theme/components/InlineState.vue';
import Spinner from '@theme/components/Spinner.vue';
import { Badge } from '@theme/components/ui/badge';
import { t } from '@theme/i18n';
import { type StatusTone, TONE_BADGE } from '@theme/lib/statusTone';
import { formatDuration, formatRelative } from '@workbench/behaviour/format';
import { computed } from 'vue';
import AdeRow from '../panel/AdeRow.vue';
import { useAdeDetailsListStore } from '../state/adeDetailsList';
import type { DbAuditApproval, DbAuditEntry } from '../wire';
import AdeOriginSession from './AdeOriginSession.vue';

// One Kira Studio action of an agent session in the Details list, with the approvals it raised.
// Read-only. The statement has its literals masked by the backend; nothing here can show a value.
const props = defineProps<{ entry: DbAuditEntry; taskId: string; archived?: boolean }>();
const emit = defineEmits<{ openSession: [sessionId: string] }>();

const list = useAdeDetailsListStore();
const STATUS_VARIANT = {
  running: 'info',
  ok: 'ok',
  error: 'error',
  refused: 'warn',
  cancelled: 'default',
} as const;
const OUTCOME_TONE: Record<string, StatusTone> = {
  approved: 'ok',
  denied: 'error',
  pending: 'warn',
};

const hasStatement = computed(() => props.entry.statement !== '');
function statusLabel(status: DbAuditEntry['status']): string {
  switch (status) {
    case 'running':
      return t('common.state.running.status');
    case 'ok':
      return t('common.done.status');
    case 'error':
      return t('common.state.failed.status');
    case 'refused':
      return t('space.ade.details.dbAudit.refused.status');
    case 'cancelled':
      return t('common.cancelled.status');
  }
}
function outcomeLabel(outcome: DbAuditApproval['outcome']): string {
  switch (outcome) {
    case 'approved':
      return t('space.ade.details.dbAudit.accepted.status');
    case 'denied':
      return t('space.ade.details.dbAudit.denied.status');
    case 'timedOut':
      return t('space.ade.details.dbAudit.timedOut.status');
    case 'pending':
      return t('common.state.pending.status');
    default:
      return t('space.ade.details.dbAudit.unanswered.status');
  }
}
function subjectLabel(a: DbAuditApproval): string {
  switch (a.subject) {
    case 'db.query':
      return t('space.ade.details.dbAudit.subjectQuery.label');
    case 'db.response':
    case 'kube.response':
    case 'exec.response':
      return t('space.ade.details.dbAudit.subjectResponse.label');
    case 'db.exemption':
      return t('space.ade.details.dbAudit.subjectExemption.label');
    case 'kube.read':
      return t('space.ade.details.dbAudit.subjectKube.label');
    case 'script.run':
      return t('space.ade.details.dbAudit.subjectScript.label');
    case 'api.request':
      return t('space.ade.details.dbAudit.subjectApi.label');
    case 'api.response':
      return t('space.ade.details.dbAudit.subjectApiResponse.label');
    case 'exec.run':
      return t('common.field.command.label');
    default:
      return a.subject;
  }
}
const outcomeVariant = (a: DbAuditApproval) => TONE_BADGE[OUTCOME_TONE[a.outcome] ?? 'warn'];
</script>

<template>
  <AdeRow
    as="div"
    :label="formatRelative(entry.startedAt)"
    data-testid="ade-details-dbaudit-entry"
    data-kind="audit"
    :data-status="entry.status"
  >
    <template #lead><CodiconIcon name="database" :size="13" /></template>
    <div class="flex min-w-0 flex-col gap-1">
      <div class="flex min-w-0 items-center gap-2">
        <span class="font-data">{{ entry.tool }}</span>
        <span v-if="entry.connectionName" class="min-w-0 truncate text-muted-foreground">{{
          entry.connectionName
        }}</span>
        <Badge :variant="STATUS_VARIANT[entry.status]">
          <Spinner v-if="entry.status === 'running'" :size="12" label="" />
          {{ statusLabel(entry.status) }}
        </Badge>
        <span v-if="entry.durationMs !== null" class="text-subtle">{{
          formatDuration(entry.durationMs)
        }}</span>
      </div>
      <InlineState
        v-if="entry.error"
        kind="error"
        class="p-0"
        data-testid="ade-details-dbaudit-error"
        >{{
          entry.error
        }}</InlineState
      >
      <ClampedContent
        v-if="hasStatement"
        :lines="2"
        class="w-full"
        :expanded="list.isExpanded(`audit:${entry.id}`)"
        toggle-testid="ade-details-dbaudit-expand"
        @update:expanded="list.setExpanded(`audit:${entry.id}`, $event)"
      >
        <pre
          class="m-0 max-w-full whitespace-pre-wrap break-all font-data text-kira-sm"
          data-testid="ade-details-dbaudit-statement"
        >{{ entry.statement }}{{ entry.statementTruncated ? '…' : '' }}</pre>
      </ClampedContent>
      <div
        v-else-if="entry.statementWithheld"
        class="text-subtle"
        data-testid="ade-details-dbaudit-withheld"
        >{{
          t('space.ade.details.dbAudit.withheld.body', { count: entry.statementLen })
        }}</div
      >
      <div
        v-else-if="entry.summary"
        class="truncate font-data text-kira-sm text-muted-foreground"
        >{{
          entry.summary
        }}</div
      >
      <div
        v-for="a in entry.approvals"
        :key="a.id"
        class="flex flex-col gap-0.5"
        data-testid="ade-details-dbaudit-approval"
        :data-outcome="a.outcome"
        :data-subject="a.subject"
      >
        <div class="flex items-center gap-2">
          <CodiconIcon name="shield" :size="12" />
          <Badge v-if="a.subject === 'db.exemption'">{{ subjectLabel(a) }}</Badge>
          <span v-else>{{ subjectLabel(a) }}</span>
          <Badge :variant="outcomeVariant(a)">{{ outcomeLabel(a.outcome) }}</Badge>
        </div>
        <template v-if="a.subject === 'db.exemption'">
          <div v-if="a.exemptionLimits.length" class="text-subtle">{{
            t('space.ade.details.dbAudit.limits.label', {
              limits: a.exemptionLimits.map((l) => `${l.name} ${l.threshold}`).join(', '),
            })
          }}</div>
          <div v-if="a.exemptionReason" class="text-subtle">{{
            t('space.ade.details.dbAudit.reason.label', { reason: a.exemptionReason })
          }}</div>
        </template>
      </div>
    </div>
    <template #actions>
      <AdeOriginSession
        :task-id="taskId"
        :session-id="entry.sessionId"
        :archived="archived"
        @open="emit('openSession', $event)"
      />
    </template>
  </AdeRow>
</template>
