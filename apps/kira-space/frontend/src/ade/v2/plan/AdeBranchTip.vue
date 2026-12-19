<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import type { Hue } from '@theme/colour';
import KeyValueList from '@theme/components/KeyValueList.vue';
import { Separator } from '@theme/components/ui/separator';
import { Tooltip, TooltipContent, TooltipTrigger } from '@theme/components/ui/tooltip';
import VarText from '@theme/components/VarText.vue';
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
const changes = computed(() => changeSizeText(props.row.branch.diffStat));
const commits = computed(
  () => props.row.branch.name !== '' && (props.row.branch.ahead > 0 || props.row.branch.behind > 0),
);
const remote = computed(() => remoteAheadText(props.row.branch));
const hasDetails = computed(
  () =>
    props.row.isReview ||
    commits.value ||
    remote.value !== '' ||
    changes.value !== '' ||
    props.row.base !== null ||
    props.row.attach !== null ||
    props.row.chips.merged.length + props.row.chips.deployed.length > 0,
);
const staleClass = (tone: string): string => (tone === 'stale' ? 'text-tone-amber' : '');
</script>

<template>
  <Tooltip v-model:open="open">
    <TooltipTrigger as-child>
      <slot />
    </TooltipTrigger>
    <TooltipContent variant="surface" side="bottom" align="start" data-testid="ade-branch-tip">
      <div class="flex flex-wrap items-center gap-1">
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
        <span v-else class="min-w-0 font-data font-medium wrap-anywhere">{{ row.name }}</span>
        <AdeRepoTag :code-repo-id="row.branch.codeRepoId" :label="row.repo" />
      </div>
      <span v-if="row.context" class="block text-kira-sm text-muted-foreground">{{
        row.context
      }}</span>
      <div class="flex flex-col items-start gap-0.5">
        <AdeChip :label="label" :tone="row.tag.tone" />
        <span class="block text-kira-sm text-muted-foreground"><VarText :parts="tagParts" /></span>
      </div>
      <Separator v-if="hasDetails" />
      <!-- Flat list: a Host row slots in after Worktree. -->
      <KeyValueList v-if="hasDetails" density="compact">
        <template v-if="row.isReview">
          <dt>{{ t('space.ade.rowTip.owner.label') }}</dt>
          <dd>{{ row.branch.owner }}</dd>
        </template>
        <template v-if="row.base">
          <dt>{{ t('space.common.base.label') }}</dt>
          <dd class="flex flex-col">
            <span class="flex items-center gap-1">
              <ColourChip
                v-if="row.base.hue"
                :hue="row.base.hue"
                class="h-auto py-0.5 whitespace-normal"
                ><VarText :parts="row.base.tip" /></ColourChip
              >
              <VarText v-else :parts="row.base.tip" />
            </span>
            <span
              v-if="row.branch.baseInferred"
              class="text-muted-foreground"
              data-testid="ade-branch-tip-base-inferred"
              >{{
                t('space.ade.branch.baseInferred.label')
              }}</span
            >
          </dd>
        </template>
        <template v-if="commits">
          <dt>{{ t('common.module.commits.label') }}</dt>
          <dd data-testid="ade-branch-tip-commits">{{
            t('space.ade.branch.aheadBehind.label', {
              ahead: row.branch.ahead,
              behind: row.branch.behind,
            })
          }}</dd>
        </template>
        <template v-if="remote">
          <dt>{{ t('space.ade.branch.remote.label') }}</dt>
          <dd data-testid="ade-branch-tip-remote">{{ remote }}</dd>
        </template>
        <template v-if="changes">
          <dt>{{ t('common.changes.label') }}</dt>
          <dd class="font-data" data-testid="ade-branch-tip-changes">{{ changes }}</dd>
        </template>
        <template v-if="row.attach">
          <dt>{{ t('common.worktree.label') }}</dt>
          <dd class="flex flex-col">
            <span>{{ row.attach.title }}</span>
            <span class="text-muted-foreground">{{ row.attach.tip }}</span>
          </dd>
        </template>
        <template v-if="row.chips.merged.length">
          <dt>{{ t('space.ade.branch.mergedInto.label') }}</dt>
          <dd class="flex flex-col">
            <span v-for="c in row.chips.merged" :key="c.label" class="flex flex-col">
              <span :class="staleClass(c.tone)">{{ c.label }}</span>
              <span class="text-muted-foreground">{{ c.tip }}</span>
            </span>
          </dd>
        </template>
        <template v-if="row.chips.deployed.length">
          <dt>{{ t('space.ade.branch.deployedTo.label') }}</dt>
          <dd class="flex flex-col">
            <span v-for="c in row.chips.deployed" :key="c.label" class="flex flex-col">
              <span :class="staleClass(c.tone)">{{ c.label }}</span>
              <span class="text-muted-foreground">{{ c.tip }}</span>
            </span>
          </dd>
        </template>
      </KeyValueList>
      <span
        v-if="row.branch.origin === 'agent'"
        class="flex items-center gap-1 text-kira-sm text-muted-foreground"
      >
        <CodiconIcon name="sparkle" :size="12" />{{ t('space.ade.agentOrigin.tooltip') }}
      </span>
    </TooltipContent>
  </Tooltip>
</template>
