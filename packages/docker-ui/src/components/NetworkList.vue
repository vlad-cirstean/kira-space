<script setup lang="ts">
import { t } from '@theme/i18n';
import { rowMeta } from '@theme/lib/rowVariants';
import { cn } from '@theme/lib/utils';
import { compareNatural, matchesQuery } from '@workbench/behaviour/match';
import { computed } from 'vue';
import { useNetworks } from '../queries';
import { useDockerUiStore } from '../state/dockerUi';
import ResourceList from './ResourceList.vue';

const ui = useDockerUiStore();
const networks = useNetworks();

const rows = computed(() => {
  return (networks.data.value ?? [])
    .filter((n) => matchesQuery(n.name, ui.search))
    .map((network) => ({ key: network.id, network }))
    .sort((a, b) => compareNatural(a.network.name, b.network.name) || compareNatural(a.key, b.key));
});

const searching = computed(() => ui.search.trim() !== '');
</script>

<template>
  <ResourceList
    :query="networks"
    :rows="rows"
    kind="network"
    icon="globe"
    :id-of="(r) => r.network.id"
    scroll-key="docker:networks"
    testid="docker-network-list"
    :empty-title="searching ? t('common.state.noMatches.empty') : t('docker.network.none.empty')"
    :empty-hint="searching ? t('docker.network.noMatches.emptyHint') : undefined"
  >
    <template #row="{ row }">
      <span class="min-w-0 flex-1 truncate">{{ row.network.name }}</span>
      <span :class="cn('w-6 shrink-0 text-center', rowMeta)">{{
        row.network.containers > 0 ? row.network.containers : ''
      }}</span>
      <span class="w-14 shrink-0 truncate text-right" :class="rowMeta">{{
        row.network.driver
      }}</span>
    </template>
  </ResourceList>
</template>
