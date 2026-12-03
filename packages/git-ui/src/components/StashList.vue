<script setup lang="ts">
/** One row per `StashEntry` in `RefsPopover.vue`; the base commit is the tooltip. The row
 * menu (`buildStashMenu`) applies or pops; row mechanics live in `StashRows.vue`. */
import type { InProgressOperation, StashEntry } from '@kira/git-ipc';
import SectionHeading from '@theme/components/SectionHeading.vue';
import { t } from '@theme/i18n';
import type { PickerList } from '../lib/pickerModel.ts';
import { buildStashMenu } from '../lib/rowMenuModel.ts';
import { isAutoStash, originLabel, stashLabel } from '../lib/stashListModel.ts';
import { shaLabel } from '../lib/text.ts';
import type { OpsState } from '../state/ops.ts';
import type { StashState } from '../state/stash.ts';
import StashRows, { type StashRowModel } from './StashRows.vue';

const props = defineProps<{
  section: PickerList<StashEntry>;
  stash: StashState;
  ops: OpsState;
  inProgress: InProgressOperation | null;
  /** `undefined`/`null` for a detached HEAD. Drives the origin chip and `buildStashMenu`'s
   * cross-branch Apply label and Pop suppression. */
  currentBranch?: string | null;
  focusedRowId?: string;
}>();

const emit = defineEmits<{
  (e: 'branchFromStash', entry: StashEntry): void;
  /** `RefsPopover.vue` closes via `closeForCheckout()` on this (focus-to-trigger before close), as checkout does. */
  (e: 'selected'): void;
}>();

function stashRowModel(entry: StashEntry): StashRowModel {
  const origin = originLabel(entry, props.currentBranch);
  return {
    id: `stash:${entry.sha}`,
    rowTooltip: t('git.stash.base.tooltip', {
      sha: shaLabel(entry.baseSha),
      subject: entry.baseSubject,
    }),
    badge: `stash@{${entry.index}}`,
    origin,
    originTooltip:
      origin === undefined ? undefined : t('git.stash.stashedFrom.tooltip', { origin }),
    auto: isAutoStash(entry),
    message: stashLabel(entry),
    messageTooltip: entry.message,
  };
}

function menuFor(entry: StashEntry) {
  return buildStashMenu(props.inProgress, entry, props.currentBranch ?? null);
}

async function onMenuSelect(id: string, entry: StashEntry): Promise<void> {
  switch (id) {
    case 'stashApply':
      await props.ops.runStashApply(entry);
      return;
    case 'stashPop':
      await props.ops.runStashPop(entry);
      return;
    case 'stashDrop':
      await props.ops.runStashDrop(entry);
      return;
    case 'stashBranch':
      emit('branchFromStash', entry);
      return;
    case 'stashShow':
      props.stash.select(entry.sha);
      emit('selected');
      return;
    default:
      return;
  }
}
</script>

<template>
  <section data-testid="branch-section" :aria-label="t('git.stash.list.label')">
    <SectionHeading :label="t('git.stash.list.label')" />
    <StashRows
      :section="section"
      :stash="stash"
      :focused-row-id="focusedRowId"
      :empty-message="t('git.stash.list.empty')"
      :row-model="stashRowModel"
      :menu-for="menuFor"
      @selected="emit('selected')"
      @menu-select="onMenuSelect"
    />
  </section>
</template>
