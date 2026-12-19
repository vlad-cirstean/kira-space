<script setup lang="ts">
import { t } from '@theme/i18n';
import { fireAndForget } from '@workbench/bridge/fireAndForget';
import { computed } from 'vue';
import { control } from '../../../bridge/control';
import PrGlyph from '../pr/PrGlyph.vue';
import { prStatusText } from '../pr/prGlyph';
import { useChangeRequests } from '../queries';
import type { BranchRowModel } from './usePlanModel';

// Reads the shared change-request cache; renders nothing without one.
const props = defineProps<{ row: BranchRowModel }>();

const crs = useChangeRequests();
const pr = computed(() => crs.data.value?.branches[props.row.id]);
</script>

<template>
  <PrGlyph
    v-if="pr"
    variant="button"
    :status="pr"
    :title="pr.title"
    :base-ref="pr.baseRef"
    :aria-label="
      t('space.ade.plan.card.openPr.aria', { title: pr.title, status: prStatusText(pr) })
    "
    testid="ade-branch-pr"
    @open="fireAndForget(control.openExternal(pr.url), 'ade.branch')"
  />
</template>
