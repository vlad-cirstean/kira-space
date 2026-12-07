<script setup lang="ts">
import { t } from '@theme/i18n';
import { rowMeta } from '@theme/lib/rowVariants';
import { cn } from '@theme/lib/utils';
import { compareNatural, matchesQuery } from '@workbench/behaviour/match';
import { computed } from 'vue';
import { useVolumes } from '../queries';
import { useDockerUiStore } from '../state/dockerUi';
import ResourceList from './ResourceList.vue';

const ui = useDockerUiStore();
const volumes = useVolumes();

const rows = computed(() => {
  return (volumes.data.value ?? [])
    .filter((v) => matchesQuery(v.name, ui.search))
    .map((volume) => ({ key: volume.name, volume }))
    .sort((a, b) => compareNatural(a.volume.name, b.volume.name) || compareNatural(a.key, b.key));
});

const searching = computed(() => ui.search.trim() !== '');
</script>

<template>
  <ResourceList
    :query="volumes"
    :rows="rows"
    kind="volume"
    icon="database"
    :id-of="(r) => r.volume.name"
    scroll-key="docker:volumes"
    testid="docker-volume-list"
    :empty-title="searching ? t('common.state.noMatches.empty') : t('docker.volume.none.empty')"
    :empty-hint="
      searching ? t('docker.volume.noMatches.emptyHint') : t('docker.volume.none.emptyHint')
    "
  >
    <template #row="{ row }">
      <span class="min-w-0 flex-1 truncate">{{ row.volume.name }}</span>
      <span :class="cn('w-6 shrink-0 text-center', rowMeta)">{{
        row.volume.usedBy.length > 0 ? row.volume.usedBy.length : ''
      }}</span>
      <span class="w-14 shrink-0 truncate text-right" :class="rowMeta">{{
        row.volume.driver
      }}</span>
    </template>
  </ResourceList>
</template>
