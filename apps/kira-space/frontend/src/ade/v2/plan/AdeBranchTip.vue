<script setup lang="ts">
import type { Hue } from '@theme/colour';
import TooltipDetails from '@theme/components/TooltipDetails.vue';
import { Tooltip, TooltipContent, TooltipTrigger } from '@theme/components/ui/tooltip';
import { t } from '@theme/i18n';
import ColourChip from '@workbench/components/ColourChip.vue';
import { computed } from 'vue';
import AdeChip from '../AdeChip.vue';
import AdeRepoTag from '../AdeRepoTag.vue';
import { tagLabel } from '../board/actions';
import { changeSizeText, remoteAheadText } from '../board/branchState';
import type { BranchRowModel } from './usePlanModel';
import { usePlanModel } from './usePlanModel';

const props = defineProps<{ row: BranchRowModel; hue: Hue | null }>();
const open = defineModel<boolean>('open');
const { liveNow } = usePlanModel();

const label = computed(() => tagLabel(props.row.tag, liveNow.value.getTime()));
const tagParts = computed(() => props.row.tag.tipParts ?? [props.row.tag.tip]);
// The waiting tag's tip is the Base row's fact; the remote-ahead tag's is the Remote commits row's.
const tagSaysOtherRow = computed(
  () =>
    (props.row.tag.kind === 'waiting' && props.row.base !== null) ||
    props.row.tag.kind === 'remoteAhead',
);
const changes = computed(() => changeSizeText(props.row.branch.diffStat));
const commits = computed(
  () => props.row.branch.name !== '' && (props.row.branch.ahead > 0 || props.row.branch.behind > 0),
);
const remote = computed(() => remoteAheadText(props.row.branch));
type Row = NonNullable<InstanceType<typeof TooltipDetails>['$props']['rows']>[number];

// A stale or unreadable target keeps its sentence; an up-to-date merge is said by its check mark,
// an up-to-date deployment still names the sha it runs.
const targetRows = (
  heading: string,
  key: string,
  targets: BranchRowModel['chips']['merged'],
  alwaysNote = false,
): Row[] =>
  targets.map((c, i) => {
    const stale = c.tone === 'stale';
    return {
      label: i === 0 ? heading : '',
      key: `${key}-${i}`,
      value: c.label,
      note: alwaysNote || c.tone !== 'muted' ? c.tip : undefined,
      class: stale ? 'text-tone-amber' : undefined,
    };
  });

const rows = computed<Row[]>(() => {
  const r = props.row;
  const out: Row[] = [
    {
      label: t('common.field.status.label'),
      key: 'status',
      noteParts: tagSaysOtherRow.value ? undefined : tagParts.value,
    },
  ];
  if (r.isReview) {
    out.push({ label: t('space.ade.rowTip.owner.label'), key: 'owner', value: r.branch.owner });
  }
  if (r.base) {
    out.push({
      label: t('space.common.base.label'),
      key: 'base',
      parts: r.base.tip,
      note: r.branch.baseInferred ? t('space.ade.branch.baseInferred.label') : undefined,
      noteTestid: 'ade-branch-tip-base-inferred',
    });
  }
  if (commits.value) {
    out.push({
      label: t('common.module.commits.label'),
      key: 'commits',
      value: t('space.ade.branch.aheadBehind.label', {
        ahead: r.branch.ahead,
        behind: r.branch.behind,
      }),
      testid: 'ade-branch-tip-commits',
    });
  }
  if (remote.value) {
    out.push({
      label: t('space.ade.branch.remote.label'),
      key: 'remote',
      value: remote.value,
      testid: 'ade-branch-tip-remote',
    });
  }
  if (changes.value) {
    out.push({
      label: t('common.changes.label'),
      key: 'changes',
      value: changes.value,
      class: 'font-data',
      testid: 'ade-branch-tip-changes',
    });
  }
  if (r.attach) {
    out.push({
      label: t('common.worktree.label'),
      key: 'worktree',
      value: r.attach.title,
      note: r.attach.tip,
    });
  }
  out.push(
    ...targetRows(t('space.ade.branch.mergedInto.label'), 'merged', r.chips.merged),
    ...targetRows(t('space.ade.branch.deployedTo.label'), 'deployed', r.chips.deployed, true),
  );
  return out;
});
</script>

<template>
  <Tooltip v-model:open="open">
    <TooltipTrigger as-child>
      <slot />
    </TooltipTrigger>
    <TooltipContent side="bottom" align="start" data-testid="ade-branch-tip">
      <TooltipDetails
        :subtitle="row.base ? undefined : row.context"
        :rows="rows"
        :hint="row.branch.origin === 'agent' ? t('space.ade.agentOrigin.tooltip') : undefined"
      >
        <template #title>
          <ColourChip
            v-if="hue"
            :hue="hue"
            data
            class="h-auto min-w-0 py-0.5 font-medium wrap-anywhere whitespace-normal"
            data-testid="ade-branch-tip-name"
            >{{
              row.name
            }}</ColourChip
          >
          <span v-else class="font-data wrap-anywhere">{{ row.name }}</span>
        </template>
        <template #title-aside>
          <AdeRepoTag :code-repo-id="row.branch.codeRepoId" :label="row.repo" />
        </template>
        <template #row-status>
          <AdeChip :label="label" :tone="row.tag.tone" />
        </template>
      </TooltipDetails>
    </TooltipContent>
  </Tooltip>
</template>
