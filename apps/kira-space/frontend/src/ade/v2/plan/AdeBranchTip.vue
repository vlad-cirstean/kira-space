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
import type { BranchRowModel } from './usePlanModel';
import { usePlanModel } from './usePlanModel';

const props = defineProps<{ row: BranchRowModel; hue: Hue | null }>();
const open = defineModel<boolean>('open');
const { liveNow } = usePlanModel();

const label = computed(() => tagLabel(props.row.tag, liveNow.value.getTime()));
const tagParts = computed(() => props.row.tag.tipParts ?? [props.row.tag.tip]);
const hasDetails = computed(
  () =>
    props.row.isReview ||
    props.row.base !== null ||
    props.row.attach !== null ||
    props.row.prog !== null ||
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
          <dd class="flex items-center gap-1">
            <ColourChip
              v-if="row.base.hue"
              :hue="row.base.hue"
              class="h-auto py-0.5 whitespace-normal"
              ><VarText :parts="row.base.tip" /></ColourChip
            >
            <VarText v-else :parts="row.base.tip" />
          </dd>
        </template>
        <template v-if="row.attach">
          <dt>{{ t('common.worktree.label') }}</dt>
          <dd class="flex flex-col">
            <span>{{ row.attach.title }}</span>
            <span class="text-muted-foreground">{{ row.attach.tip }}</span>
          </dd>
        </template>
        <template v-if="row.prog">
          <dt>{{ t('space.common.step.label') }}</dt>
          <dd class="flex flex-col">
            <span
              v-for="r in row.prog.tipRows"
              :key="r.id"
              :class="r.current ? 'font-medium text-fg' : undefined"
              data-testid="ade-branch-tip-step"
              >{{
                t('common.dotPair.label', { first: r.label, second: r.value })
              }}</span
            >
          </dd>
        </template>
        <template v-if="row.chips.merged.length">
          <dt>{{ t('space.ade.branchPanel.mergedInto.label') }}</dt>
          <dd class="flex flex-col">
            <span v-for="c in row.chips.merged" :key="c.label" class="flex flex-col">
              <span :class="staleClass(c.tone)">{{ c.label }}</span>
              <span class="text-muted-foreground">{{ c.tip }}</span>
            </span>
          </dd>
        </template>
        <template v-if="row.chips.deployed.length">
          <dt>{{ t('space.ade.branchPanel.deployedTo.label') }}</dt>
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
