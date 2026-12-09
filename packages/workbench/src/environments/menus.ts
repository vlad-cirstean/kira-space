import { t } from '@theme/i18n';
import { ICON } from '@theme/icons';
import type { MenuItem } from '../state/contextMenu';

// The editor's menus, run by EnvironmentsMatrix.vue: the printed chord and the keydown reach
// the same item.

export interface VariableCellMenuActions {
  edit(): void;
  copy(): void;
  paste(): void;
  clear(): void;
  history(): void;
}

/** One cell; `canCopy` is false for a secret (its value is not in the renderer). */
export function variableCellMenu(
  actions: VariableCellMenuActions,
  state: { editable: boolean; canCopy: boolean; canClear: boolean; canHistory: boolean },
): MenuItem[] {
  return [
    {
      type: 'item',
      id: 'edit',
      label: t('common.action.edit.label'),
      icon: ICON.edit,
      disabled: !state.editable,
      shortcut: 'grid.edit',
      run: actions.edit,
    },
    {
      type: 'item',
      id: 'copy',
      label: t('common.action.copy.label'),
      icon: ICON.copy,
      disabled: !state.canCopy,
      shortcut: 'grid.copy',
      run: actions.copy,
    },
    {
      type: 'item',
      id: 'paste',
      label: t('common.action.paste.label'),
      icon: 'clippy',
      disabled: !state.editable,
      shortcut: 'grid.paste',
      run: actions.paste,
    },
    {
      type: 'item',
      id: 'clear',
      label: t('workbench.environments.variables.cell.clear.label'),
      icon: 'discard',
      disabled: !state.editable || !state.canClear,
      run: actions.clear,
    },
    { type: 'separator' },
    {
      type: 'item',
      id: 'history',
      label: t('common.module.history.label'),
      icon: ICON.history,
      disabled: !state.canHistory,
      run: actions.history,
    },
  ];
}

export interface VariableRowMenuActions {
  rename(): void;
  describe(): void;
  copyReference(): void;
  /** Shares or unshares the variable in one environment. */
  share(environmentId: string, on: boolean): void;
  history(): void;
  remove(): void;
}

export function variableRowMenu(
  actions: VariableRowMenuActions,
  state: {
    editable: boolean;
    canHistory: boolean;
    environments: readonly { id: string; name: string; shared: boolean }[];
  },
): MenuItem[] {
  const items: MenuItem[] = [
    {
      type: 'item',
      id: 'rename',
      label: t('common.action.rename.label'),
      icon: ICON.rename,
      disabled: !state.editable,
      shortcut: 'grid.rename',
      run: actions.rename,
    },
    {
      type: 'item',
      id: 'describe',
      label: t('workbench.environments.variables.row.describe.label'),
      icon: 'note',
      disabled: !state.editable,
      run: actions.describe,
    },
    {
      type: 'item',
      id: 'copy-reference',
      label: t('workbench.environments.variables.row.copyReference.label'),
      icon: ICON.copy,
      run: actions.copyReference,
    },
  ];
  if (state.environments.length > 0) {
    items.push({
      type: 'submenu',
      id: 'share',
      label: t('workbench.environments.variables.row.share.label'),
      icon: 'hubot',
      items: state.environments.map(
        (env): MenuItem => ({
          type: 'checkbox',
          id: `share-${env.id}`,
          label: env.name,
          checked: env.shared,
          run: () => actions.share(env.id, !env.shared),
        }),
      ),
    });
  }
  items.push(
    {
      type: 'item',
      id: 'history',
      label: t('common.module.history.label'),
      icon: ICON.history,
      disabled: !state.canHistory,
      run: actions.history,
    },
    { type: 'separator' },
    {
      type: 'item',
      id: 'delete',
      label: t('common.action.delete.label'),
      icon: ICON.delete,
      danger: true,
      disabled: !state.editable,
      shortcut: 'grid.deleteRows',
      run: actions.remove,
    },
  );
  return items;
}

export interface VariableColumnMenuActions {
  moveLeft(): void;
  moveRight(): void;
  rename(): void;
  agentAccess(): void;
  yaml(): void;
  duplicate(): void;
  remove(): void;
}

/** An environment column's menu; the collection's default column passes `environment: false`. */
export function variableColumnMenu(
  actions: VariableColumnMenuActions,
  environment: boolean,
  position: { first: boolean; last: boolean } = { first: true, last: true },
): MenuItem[] {
  const file: MenuItem[] = [
    {
      type: 'item',
      id: 'yaml',
      label: t('workbench.environments.variables.column.yaml.label'),
      icon: 'file-code',
      run: actions.yaml,
    },
  ];
  if (!environment) return file;
  return [
    {
      type: 'item',
      id: 'rename',
      label: t('workbench.environments.variables.column.rename.label'),
      icon: ICON.rename,
      run: actions.rename,
    },
    {
      type: 'item',
      id: 'agent',
      label: t('workbench.environments.variables.column.agent.label'),
      icon: 'hubot',
      run: actions.agentAccess,
    },
    ...file,
    { type: 'separator' },
    {
      type: 'item',
      id: 'move-left',
      label: t('workbench.environments.variables.column.moveLeft.label'),
      icon: 'arrow-left',
      disabled: position.first,
      run: actions.moveLeft,
    },
    {
      type: 'item',
      id: 'move-right',
      label: t('workbench.environments.variables.column.moveRight.label'),
      icon: 'arrow-right',
      disabled: position.last,
      run: actions.moveRight,
    },
    { type: 'separator' },
    {
      type: 'item',
      id: 'duplicate',
      label: t('common.action.duplicate.label'),
      icon: ICON.duplicate,
      run: actions.duplicate,
    },
    {
      type: 'item',
      id: 'delete',
      label: t('common.action.delete.label'),
      icon: ICON.delete,
      danger: true,
      run: actions.remove,
    },
  ];
}
