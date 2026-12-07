<script setup lang="ts">
import { t } from '@theme/i18n';
import { rowMeta } from '@theme/lib/rowVariants';
import { cn } from '@theme/lib/utils';
import { formatBytes } from '@workbench/behaviour/format';
import { compareNatural, matchesQuery } from '@workbench/behaviour/match';
import Identifier from '@workbench/components/Identifier.vue';
import { computed } from 'vue';
import { shortId } from '../lib/format';
import { useImages } from '../queries';
import { useDockerUiStore } from '../state/dockerUi';
import ResourceList from './ResourceList.vue';

const ui = useDockerUiStore();
const images = useImages();

const rows = computed(() => {
  return (images.data.value ?? [])
    .filter((i) => matchesQuery(i.id, ui.search) || i.tags.some((t) => matchesQuery(t, ui.search)))
    .map((image) => ({ key: image.id, image, title: image.tags[0] ?? '<none>' }))
    .sort((a, b) => compareNatural(a.title, b.title) || compareNatural(a.key, b.key));
});

const searching = computed(() => ui.search.trim() !== '');
</script>

<template>
  <ResourceList
    :query="images"
    :rows="rows"
    kind="image"
    icon="package"
    :id-of="(r) => r.image.id"
    scroll-key="docker:images"
    testid="docker-image-list"
    :empty-title="searching ? t('common.state.noMatches.empty') : t('docker.image.none.empty')"
    :empty-hint="
      searching ? t('docker.image.noMatches.emptyHint') : t('docker.image.none.emptyHint')
    "
  >
    <template #row="{ row }">
      <span class="min-w-0 flex-1 truncate">
        {{ row.title }}
        <span v-if="row.image.tags.length > 1" class="text-kira-sm text-muted-foreground"
          >+{{ row.image.tags.length - 1 }}</span
        >
        <Identifier
          v-if="row.image.dangling"
          :value="row.image.id"
          :short="shortId"
          :class="rowMeta"
        />
      </span>
      <span :class="cn('w-6 shrink-0 text-center', rowMeta)">{{
        row.image.containers > 0 ? row.image.containers : ''
      }}</span>
      <span class="w-14 shrink-0 text-right font-data" :class="rowMeta">{{
        formatBytes(row.image.size)
      }}</span>
    </template>
  </ResourceList>
</template>
