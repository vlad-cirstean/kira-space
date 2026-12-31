<script setup lang="ts">
import StatusDot from '@theme/components/StatusDot.vue';
import { Badge } from '@theme/components/ui/badge';
import { Button } from '@theme/components/ui/button';
import { t } from '@theme/i18n';
import { useApprovals } from '@workbench/approvals/approvalsQueries';
import { computed } from 'vue';
import { usePhoneBoard } from './state/usePhoneBoard';
import { runNeedsYou, usePhoneRuns } from './state/usePhoneStatus';

// Plain links: each tab is its own route, so back and reload work.
const { nowMs } = usePhoneBoard();
const runs = usePhoneRuns();
const { data: approvals } = useApprovals();
const approvalCount = computed(() => approvals.value?.length ?? 0);
// Amber dot: a script run wants you.
const runAlert = computed(() => (runs.data.value ?? []).some((r) => runNeedsYou(r, nowMs.value)));
const TABS = [
  { to: '/later', label: 'common.later.label', id: 'later' },
  { to: '/plan', label: 'space.common.plan.label', id: 'plan' },
  { to: '/activity', label: 'common.activity.label', id: 'activity' },
] as const;
</script>

<template>
  <nav
    class="flex border-t border-border bg-chrome pb-[env(safe-area-inset-bottom)]"
    :aria-label="t('mobile.tabs.nav.aria')"
  >
    <Button
      v-for="tab in TABS"
      :key="tab.id"
      as-child
      variant="toolbar"
      size="touch"
      class="h-auto min-h-12 flex-1 gap-1.5 rounded-none px-0 text-kira-md font-normal aria-[current=page]:font-medium aria-[current=page]:text-fg"
    >
      <RouterLink :to="tab.to" :data-testid="`tab-${tab.id}`">
        {{ t(tab.label) }}
        <Badge
          v-if="tab.id === 'plan' && approvalCount > 0"
          variant="count"
          data-testid="tab-plan-badge"
          >{{
            approvalCount
          }}</Badge
        >
        <StatusDot
          v-if="tab.id === 'activity' && runAlert"
          tone="warn"
          :label="t('mobile.tabs.activity.runAlert.label')"
          data-testid="tab-activity-dot"
        />
      </RouterLink>
    </Button>
  </nav>
</template>
