<script setup lang="ts">
import EmptyState from '@theme/components/EmptyState.vue';
import { EmptyDescription } from '@theme/components/ui/empty';
import { t } from '@theme/i18n';
import CatalogText from '@theme/i18n/CatalogText.vue';
/** Unborn HEAD (zero rows): a one-line explanation, not an empty `CommitGrid.vue`. Takes the unborn `head` variant:
 *  only the branch name is needed. */
import { STATE_ICONS } from '../icons/index.ts';

defineProps<{ branchName: string }>();
</script>

<template>
  <EmptyState
    fill
    data-testid="empty-repository-panel"
    :icon="STATE_ICONS.commit"
    :title="t('git.emptyRepository.title')"
  >
    <EmptyDescription class="max-w-105">
      <CatalogText k="git.emptyRepository.description">
        <template #branch><strong>{{ branchName }}</strong></template>
      </CatalogText>
    </EmptyDescription>
  </EmptyState>
</template>
