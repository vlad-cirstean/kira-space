<script setup lang="ts">
/**
 * One row per `StashEntry` in `RefsPopover.vue`, beside `TagList.vue`: message, relative date, file
 * count and a `-u` marker. No filter box: `RefsPopover.vue`'s filter scopes to the active tab and
 * hands this component an already filtered/capped `section` prop, the `TagList.vue` contract. The
 * base commit (short sha + `baseSubject`) is the row's tooltip; `StashDetailPane.vue` states it in
 * full on selection.
 *
 * A row click selects the entry (`StashState.select`), not apply/pop; the row menu
 * (`buildStashMenu`) does that, mirroring `TagList.vue`'s "click checks out, menu does everything
 * else". The row list itself (selection, row-menu open/select, `Show N more`/empty markup) lives in
 * `StashRows.vue`; this file keeps its row fields (`stashRowModel`) and menu action set.
 */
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
  /** Already filtered/ordered/capped by `pickerModel.ts` — this component only renders
   *  it, the same contract `TagList.vue` has had since P6. */
  section: PickerList<StashEntry>;
  stash: StashState;
  ops: OpsState;
  inProgress: InProgressOperation | null;
  /** The currently checked-out branch — `undefined`/`null` for a detached HEAD. Drives
   *  the origin-branch chip and `buildStashMenu`'s own cross-branch Apply label/Pop suppression. */
  currentBranch?: string | null;
  /** See `TagList.vue`'s own doc comment on this prop. */
  focusedRowId?: string;
}>();

/** Bubbled to `RefsPopover.vue` → `App.vue`, which owns `StashDialog.vue`'s branch-mode state —
 *  mirroring `createBranchHere`'s own App.vue-owned dialog state (this component has nowhere of
 *  its own to render a name-entry dialog into). */
const emit = defineEmits<{
  (e: 'branchFromStash', entry: StashEntry): void;
  /** P77 §14 (N9): `RefsPopover.vue` closes the panel through `closeForCheckout()` on this — the
   *  same focus-to-trigger-before-close fix a checkout already gets, so the pane the click fills
   *  is not left behind the popover. */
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
