<script setup lang="ts">
/** The main button follows the resolved default; the chevron lists the explicit strategies
 * plus the default, each running Pull at once. "Default" previews the live resolution. */

import type { PullStrategy, PullStrategySource } from '@kira/git-ipc';
import CodiconIcon from '@theme/CodiconIcon.vue';
import SplitButton from '@theme/components/SplitButton.vue';
import { DropdownMenuContent } from '@theme/components/ui/dropdown-menu';
import { t } from '@theme/i18n';
import MenuItems from '@workbench/components/MenuItems.vue';
import { computed, ref, watch } from 'vue';
import { type MenuSection, sectionsToMenuItems } from '../lib/menuModel.ts';
import { describePullStrategySource, pullStrategyLabel } from '../lib/pullStrategyModel.ts';
import type { OpsState } from '../state/ops.ts';

const props = defineProps<{
  ops: OpsState;
  remote: string;
  branch: string;
  disabled: boolean;
}>();

const isOpen = ref(false);
type Preview =
  | { kind: 'resolving' }
  | { kind: 'ready'; strategy: PullStrategy; source: PullStrategySource };
const preview = ref<Preview | undefined>(undefined);

const lastRun = computed(() => props.ops.pullStrategy.value);
const mainTitle = computed(() => {
  const last = lastRun.value;
  return last
    ? t('git.toolbar.pullLast.tooltip', {
        strategy: pullStrategyLabel(last.strategy),
        source: describePullStrategySource(last.source),
      })
    : t('git.toolbar.pull.hint');
});

const STRATEGIES: readonly PullStrategy[] = ['ff-only', 'merge', 'rebase'];
const DEFAULT_ID = 'pull-strategy-default';

const menuSections = computed<MenuSection[]>(() => [
  {
    items: [
      {
        id: DEFAULT_ID,
        label: t('git.toolbar.pullDefault.label'),
        disabled: false,
        disabledReason: undefined,
        detail:
          preview.value?.kind === 'resolving'
            ? t('git.toolbar.pullResolving.loading')
            : preview.value
              ? t('common.withDetail.label', {
                  first: pullStrategyLabel(preview.value.strategy),
                  second: describePullStrategySource(preview.value.source),
                })
              : undefined,
      },
      ...STRATEGIES.map((strategy) => ({
        id: `pull-strategy-${strategy}`,
        label: pullStrategyLabel(strategy),
        disabled: false,
        disabledReason: undefined,
      })),
    ],
  },
]);

function onMenuSelect(id: string): Promise<void> {
  if (id === DEFAULT_ID) return runDefault();
  return runWith(id.slice('pull-strategy-'.length) as PullStrategy);
}

const menuItems = computed(() => sectionsToMenuItems(menuSections.value, onMenuSelect));

function close(): void {
  isOpen.value = false;
}

// Drops a slow preflight answer that no longer matches the current open/branch.
let previewSeq = 0;

async function onOpenChange(value: boolean): Promise<void> {
  isOpen.value = value;
  if (!value) return;
  const seq = ++previewSeq;
  preview.value = { kind: 'resolving' };
  let next: Preview | undefined;
  try {
    const pre = await props.ops.previewPullStrategy(props.branch);
    if (pre) next = { kind: 'ready', strategy: pre.strategy, source: pre.source };
  } catch {
    // The preview is a hint only; without it the item shows no detail and Pull still works.
  }
  if (seq === previewSeq) preview.value = next;
}

watch(
  () => props.branch,
  () => {
    previewSeq++;
    preview.value = undefined;
  },
);

async function runDefault(): Promise<void> {
  close();
  await props.ops.runPull(props.remote, props.branch);
}

async function runWith(strategy: PullStrategy): Promise<void> {
  close();
  await props.ops.runPull(props.remote, props.branch, strategy);
}

// Forwarded so the palette's `pull` action reaches the same default-strategy path as the toolbar's
// Pull button.
defineExpose({ run: runDefault });
</script>

<template>
  <SplitButton
    :open="isOpen"
    :disabled="disabled"
    :tooltip="mainTitle"
    :chevron-label="t('git.toolbar.pullOptions.aria')"
    chevron-testid="pull-strategy-trigger"
    data-testid="pull-button"
    @click="runDefault"
    @update:open="onOpenChange"
  >
    <CodiconIcon name="repo-pull" :size="13" />
    {{ t('common.action.pull.label') }}
    <template #menu>
      <DropdownMenuContent align="start" :aria-label="t('git.toolbar.pullStrategy.aria')">
        <MenuItems :items="menuItems" />
      </DropdownMenuContent>
    </template>
  </SplitButton>
</template>
