<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import BranchChip from '@theme/components/BranchChip.vue';
import { Badge } from '@theme/components/ui/badge';
import { t } from '@theme/i18n';
import { computed } from 'vue';
import { pushState } from '../board/branchState';
import AdeAttachTip from './AdeAttachTip.vue';
import { ATTACH_GLYPH } from './glyphs';
import type { BranchRowModel } from './usePlanModel';

// The marks after a branch name: pushed badge, attach state glyph, checked-out chip.
const props = defineProps<{ row: BranchRowModel; chipClass: string }>();
const pushed = computed(() => pushState(props.row.branch) === 'pushed');
</script>

<template>
  <Badge v-if="pushed" class="shrink-0" data-testid="ade-branch-pushed">{{
    t('space.ade.artifacts.status.pushed.status')
  }}</Badge>
  <AdeAttachTip v-if="row.attach" :attach="row.attach">
    <span
      role="img"
      class="inline-flex shrink-0 text-subtle"
      :aria-label="row.attach.tip"
      :data-testid="`ade-branch-${row.attach.state}`"
    >
      <CodiconIcon :name="ATTACH_GLYPH[row.attach.state].icon" :size="13" />
    </span>
  </AdeAttachTip>
  <AdeAttachTip v-if="row.checkedOut" :attach="row.attach">
    <BranchChip
      :name="t('space.ade.plan.branchRow.checkedOut.label', { branch: row.checkedOut })"
      variant="warn"
      :class="`${chipClass} shrink-0`"
      data-testid="ade-branch-checked-out"
    />
  </AdeAttachTip>
</template>
