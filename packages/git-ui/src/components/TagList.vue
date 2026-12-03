<script setup lang="ts">
/** Picker's tags section: renders the filtered/sorted/capped list `RefsPopover.vue` hands it, with the
 *  annotated/lightweight distinction and its own ref-scoped menu (tag rows live in this template). */
import { shortSha } from '@kira/git-core';
import type { InProgressOperation, RefRow } from '@kira/git-ipc';
import CodiconIcon from '@theme/CodiconIcon.vue';
import InlineState from '@theme/components/InlineState.vue';
import SectionHeading from '@theme/components/SectionHeading.vue';
import { t } from '@theme/i18n';
import { rowMeta, rowVariants } from '@theme/lib/rowVariants';
import { cn } from '@theme/lib/utils';
import Identifier from '@workbench/components/Identifier.vue';
import { inject } from 'vue';
import { PICKER_FOCUS_ROW } from '../lib/pickerNav.ts';
import type { RefListSection } from '../lib/refListModel.ts';
import { buildRefMenu } from '../lib/rowMenuModel.ts';
import { useSectionMenu } from '../lib/useSectionMenu.ts';
import type { OpsState } from '../state/ops.ts';
import RowActionsButton from './RowActionsButton.vue';

const props = defineProps<{
  section: RefListSection;
  ops: OpsState;
  knownRemotes: readonly string[];
  inProgress: InProgressOperation | null;
  /** Roving-tabindex current row id (`RefsPopover.vue`'s `activeRowId`); key handling lives there. */
  focusedRowId?: string;
}>();

const emit = defineEmits<(e: 'checkedOut') => void>();

async function checkout(row: RefRow): Promise<void> {
  emit('checkedOut');
  await props.ops.runCheckout(row.shortName, 'switch');
}

/** The commit a tag resolves to: the peeled commit for an annotated tag (its `objectId` is the TAG OBJECT's), else
 *  the ref's `objectId`. */
function targetCommit(row: RefRow): string {
  return row.peeledObjectId ?? row.objectId;
}

const rowMenu = useSectionMenu();
const focusRow = inject(PICKER_FOCUS_ROW, () => undefined);

function onContextMenu(event: MouseEvent, row: RefRow): void {
  focusRow(`tag:${row.refname}`);
  rowMenu.openAt(event, menuFor(row), (id) => onRefMenuSelect(row, id));
}

function menuFor(row: RefRow) {
  return buildRefMenu({
    kind: 'tag',
    shortName: row.shortName,
    isHead: false,
    knownRemotes: props.knownRemotes,
    inProgress: props.inProgress,
  });
}

async function onRefMenuSelect(row: RefRow, id: string): Promise<void> {
  if (id === 'checkoutRef') {
    await checkout(row);
    return;
  }
  if (id === 'deleteRef') {
    await props.ops.tagDelete(row.shortName);
    return;
  }
  if (id.startsWith('pushRef:')) {
    await props.ops.tagPush(id.slice('pushRef:'.length), [row.shortName]);
    return;
  }
  if (id.startsWith('deleteRemoteRef:')) {
    await props.ops.tagDeleteRemote(id.slice('deleteRemoteRef:'.length), row.shortName);
  }
}
</script>

<template>
  <section :aria-label="t('git.tag.list.label')">
    <SectionHeading :label="t('git.tag.list.label')" />
    <div
      data-testid="branch-row"
      v-for="row in section.visible"
      :key="row.refname"
      class="flex items-center gap-0.5 px-1"
      :data-row-id="`tag:${row.refname}`"
      :tabindex="focusedRowId === `tag:${row.refname}` ? 0 : -1"
    >
      <button
        data-testid="branch-row-main"
        type="button"
        :class="cn(rowVariants(), 'flex-1 min-w-0 text-left')"
        @click="checkout(row)"
      >
        <CodiconIcon name="tag" :size="13" :class="row.annotation ? '' : 'text-muted-foreground'" />
        <span class="truncate">{{ row.shortName }}</span>
        <span :class="rowMeta">{{
          row.annotation ? t('git.tag.annotated.status') : t('git.tag.lightweight.status')
        }}</span>
        <span
          v-if="row.annotation"
          :class="cn('flex-1 min-w-0 truncate', rowMeta)"
          :data-kira-tip="row.annotation.subject"
        >
          {{ row.annotation.subject }}
        </span>
        <Identifier :value="targetCommit(row)" :short="shortSha" :class="rowMeta" />
      </button>
      <RowActionsButton
        @click="rowMenu.openFromButton($event, menuFor(row), (id) => onRefMenuSelect(row, id))"
        @contextmenu="onContextMenu($event, row)"
      />
    </div>
    <InlineState v-if="section.visible.length === 0" kind="empty">{{
      t('git.tag.list.empty')
    }}</InlineState>
  </section>
</template>
