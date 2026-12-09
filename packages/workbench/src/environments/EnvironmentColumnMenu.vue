<script setup lang="ts">
import { joinSentences, t } from '@theme/i18n';
import { ICON } from '@theme/icons';
import MenuIconButton from '@workbench/components/MenuIconButton.vue';
import { useConfirmDialogStore } from '@workbench/state/confirmDialog';
import { computed } from 'vue';
import { useEnvironmentFileEditorStore } from './fileEditor';
import type { MatrixOwner } from './matrixModel';
import { variableColumnMenu } from './menus';
import { useEnvironmentsStore } from './store';

// The column header ⋯ menu: its YAML file, and for an environment name and colour, agent access,
// duplicate, delete.
const props = defineProps<{ owner: MatrixOwner }>();

const dialog = useEnvironmentFileEditorStore();
const environmentsStore = useEnvironmentsStore();
const confirmDialogStore = useConfirmDialogStore();

async function remove(): Promise<void> {
  const confirmed = await confirmDialogStore.confirm({
    title: t('workbench.environments.deleteConfirm.title'),
    message: joinSentences(
      t('workbench.environments.deleteConfirm.body', { name: props.owner.name }),
      t('common.confirm.irreversible.body'),
    ),
    confirmLabel: t('common.action.delete.label'),
    tone: 'danger',
  });
  if (confirmed) await environmentsStore.deleteEnvironment(props.owner.id);
}

// Environment order is the saved order of the columns: move swaps with the neighbour.
const ids = computed(() => environmentsStore.environments.map((e) => e.id));
const index = computed(() => ids.value.indexOf(props.owner.id));
function move(by: -1 | 1): void {
  const next = [...ids.value];
  const to = index.value + by;
  if (index.value < 0 || to < 0 || to >= next.length) return;
  [next[index.value], next[to]] = [next[to] as string, next[index.value] as string];
  void environmentsStore.reorderEnvironments(next);
}

function items() {
  return variableColumnMenu(
    {
      moveLeft: () => move(-1),
      moveRight: () => move(1),
      rename: () => dialog.open(props.owner.file, 'environment'),
      agentAccess: () => dialog.open(props.owner.file, 'agent'),
      yaml: () => dialog.open(props.owner.file, 'yaml'),
      duplicate: () => void environmentsStore.duplicateEnvironment(props.owner.id),
      remove: () => void remove(),
    },
    props.owner.scope === 'environment',
    { first: index.value <= 0, last: index.value === ids.value.length - 1 },
  );
}
</script>

<template>
  <MenuIconButton
    :icon="ICON.moreActions"
    :label="t('workbench.environments.variables.actions.aria', { name: owner.name })"
    :items="items"
    :data-testid="`matrix-col-menu-${owner.id}`"
  />
</template>
