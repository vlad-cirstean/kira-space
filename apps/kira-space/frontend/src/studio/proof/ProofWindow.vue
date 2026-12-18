<script setup lang="ts">
import EmptyState from '@theme/components/EmptyState.vue';
import { t } from '@theme/i18n';
import { paneFrame, windowBody, windowTabStrip } from '@theme/lib/frames';
import { cn } from '@theme/lib/utils';
import QueryState from '@workbench/components/QueryState.vue';
import TabStrip from '@workbench/components/TabStrip.vue';
import { computed, ref, useTemplateRef, watch } from 'vue';
import ProofHeader from './ProofHeader.vue';
import ProofScreenshotMenu from './ProofScreenshotMenu.vue';
import ProofShotStatus from './ProofShotStatus.vue';
import ProofStaleStrip from './ProofStaleStrip.vue';
import ProofStepView from './ProofStepView.vue';
import { type ProofStaleState, useProofSession, useProofStale } from './queries';
import { useProofWindowStore } from './state';
import { createProofTabHost, type ProofTab, proofTabId } from './tabHost';

// One proof per window: its current revision's step tabs.
const store = useProofWindowStore();
const centre = useTemplateRef<HTMLElement>('centre');
const session = useProofSession(() => store.sessionId);
const fresh = useProofStale(() => store.sessionId, session);
// A capture batch keeps its start marker state, so every image agrees.
const staleShown = ref<ProofStaleState | null>(fresh.state.value);
watch([fresh.state, () => store.capturing], ([state, capturing]) => {
  if (!capturing) staleShown.value = state;
});
const detail = computed(() => session.data.value ?? null);

const revision = computed(() => detail.value?.current ?? null);
const baseTabs = computed<ProofTab[]>(() => {
  const rev = revision.value;
  if (!rev) return [];
  return rev.steps.map((meta) => ({
    id: proofTabId(rev.rev, meta.ordinal),
    kind: 'step',
    state: { rev: rev.rev, meta },
    active: false,
  }));
});
// A stale id (after a new revision lands) falls back to the same step number, then the first.
const activeId = computed<string | null>(() => {
  const list = baseTabs.value;
  const wanted = store.activeId;
  if (wanted && list.some((tab) => tab.id === wanted)) return wanted;
  const ordinal = wanted ? Number(wanted.split(':')[1]) : null;
  return list.find((tab) => tab.state.meta.ordinal === ordinal)?.id ?? list[0]?.id ?? null;
});
const tabs = computed(() =>
  baseTabs.value.map((tab) => ({ ...tab, active: tab.id === activeId.value })),
);
const activeTab = computed(() => tabs.value.find((tab) => tab.active) ?? null);

const host = createProofTabHost(tabs, activeId, store);
</script>

<template>
  <div class="flex h-full flex-col" data-testid="proof-window">
    <ProofHeader
      :detail="detail"
      :steps="revision?.steps.length ?? 0"
      :loading="!!store.sessionId && session.isPending.value"
    >
      <ProofScreenshotMenu
        v-if="detail"
        :target="centre"
        :tabs="tabs"
        :session-name="detail.name"
      />
    </ProofHeader>
    <ProofShotStatus v-if="detail && store.shotResult" />
    <div :class="windowBody">
      <section
        ref="centre"
        :class="cn(paneFrame, 'flex flex-1 flex-col')"
        :aria-label="t('studio.proof.kind.label')"
        data-testid="proof-centre"
      >
        <ProofStaleStrip
          v-if="staleShown"
          :state="staleShown"
          :disabled="store.capturing"
          @reload="fresh.reload()"
        />
        <QueryState v-if="store.sessionId" :query="session">
          <template #default="{ data }">
            <p
              v-if="data.summary"
              class="max-h-[40%] shrink-0 select-text overflow-y-auto whitespace-pre-line break-words px-3 py-2 leading-normal"
              :aria-label="t('studio.proof.summary.aria')"
              data-testid="proof-summary"
              >{{
                data.summary
              }}</p
            >
            <div
              :class="windowTabStrip"
              :aria-label="t('studio.proof.tabs.aria')"
              data-testid="proof-tabs"
            >
              <TabStrip :host="host" />
            </div>
            <div class="min-h-0 flex-1" data-testid="proof-body">
              <ProofStepView
                v-if="activeTab"
                :key="activeTab.id"
                :session-id="data.id"
                :rev="activeTab.state.rev"
                :ordinal="activeTab.state.meta.ordinal"
              />
            </div>
          </template>
        </QueryState>
        <EmptyState
          v-else
          fill
          icon="checklist"
          :title="t('studio.proof.session.empty.emptyHint')"
          data-testid="proof-empty"
        />
      </section>
    </div>
  </div>
</template>
