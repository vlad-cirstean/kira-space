import { t } from '@theme/i18n';
import { useAgentInfo, useAgentList } from '@workbench/agent/agentInfo';
import type { MenuItem } from '@workbench/state/contextMenu';
import { computed, type MaybeRefOrGetter, toValue } from 'vue';
import { openRepoTerminalTab } from '../../../state/repoTabs';
import { taskPatch } from '../board/panelFacts';
import { type Gate, type LaunchTarget, launchTargets } from '../board/taskLaunch';
import { usePlanModel } from '../plan/usePlanModel';
import { useStartAdHoc, useUpdateTask } from '../queries';
import { useAdeSandboxStore } from '../state/adeSandbox';
import type { LaunchSandbox } from '../wire';
import { useAgentStart } from './useAgentStart';

/** A branch-worktree terminal in the Git module, or an agent session with no first message. */
export function useTaskLaunch(
  taskId: MaybeRefOrGetter<string>,
  branchId?: MaybeRefOrGetter<string | undefined>,
) {
  const { model, sessions } = usePlanModel();
  const agentStart = useAgentStart();
  const start = useStartAdHoc();
  const update = useUpdateTask();
  const sandboxStore = useAdeSandboxStore();
  const { info } = useAgentInfo();
  const { list } = useAgentList();

  const card = computed(() => model.value?.cardFor(toValue(taskId)) ?? null);
  const targets = computed(() => {
    const only = branchId ? toValue(branchId) : undefined;
    const rows = (card.value?.rows ?? []).filter((r) => only === undefined || r.id === only);
    const state = card.value?.task.orchestrator.state;
    return launchTargets(rows, sessions.value, state === 'live' || state === 'busy');
  });

  function openTerminal(target: LaunchTarget): void {
    openRepoTerminalTab(target.codeRepoId, target.worktree, {
      command: '',
      kind: 'shell',
      color: 'none',
      label: t('common.dotPair.label', { first: card.value?.title ?? '', second: target.branch }),
    });
  }

  /** `provider` "" runs the Agent setting's provider. */
  function startAgent(target: LaunchTarget, provider = ''): Promise<void> {
    return agentStart.run(toValue(taskId), target.branchId, () =>
      start.mutateAsync({ branchId: target.branchId, provider }),
    );
  }

  const usable = computed(() => targets.value.length > 0);
  // Two or more installed providers: one entry per provider; one keeps the plain menu.
  const providers = computed(() => list.value.filter((e) => e.available));

  const where = (x: LaunchTarget): string =>
    t('common.dotPair.label', { first: x.repo, second: x.branch || t('common.newBranch.label') });
  const agentLabelOf = (product: string): string =>
    t('space.ade.taskLaunch.agent.label', { agent: product });
  const hint = (g: Gate): string | undefined => (g.reason ? t(g.reason) : undefined);

  function terminalItem(x: LaunchTarget, label: string): MenuItem {
    return {
      type: 'item',
      id: `ade-task-launch-terminal-${x.branchId}`,
      label,
      icon: 'terminal-bash',
      disabled: x.terminal.disabled,
      hint: hint(x.terminal),
      run: () => openTerminal(x),
    };
  }

  function agentItem(x: LaunchTarget, label: string, provider?: string): MenuItem {
    return {
      type: 'item',
      id: provider
        ? `ade-task-launch-agent-${provider}-${x.branchId}`
        : `ade-task-launch-agent-${x.branchId}`,
      label,
      icon: 'robot',
      disabled: x.agent.disabled,
      hint: hint(x.agent),
      run: () => startAgent(x, provider ?? ''),
    };
  }

  const sandbox = computed<LaunchSandbox>(
    () => card.value?.task.sandbox ?? { access: 'off', harden: false, network: 'on', hosts: [] },
  );

  function setSandbox(next: LaunchSandbox): Promise<unknown> {
    return update.mutateAsync({ taskId: toValue(taskId), patch: taskPatch({ sandbox: next }) });
  }

  const NETWORK_LABEL = {
    on: 'space.ade.taskLaunch.sandbox.networkOn.label',
    off: 'space.ade.taskLaunch.sandbox.networkOff.label',
    allowlist: 'space.ade.taskLaunch.sandbox.networkAllowlist.label',
  } as const;
  const HOSTS_SHOWN = 3;
  function hostsDetail(hosts: readonly string[]): string | undefined {
    if (hosts.length === 0) return undefined;
    const shown = hosts.slice(0, HOSTS_SHOWN).join(', ');
    return hosts.length > HOSTS_SHOWN
      ? t('space.ade.taskLaunch.sandbox.hostsMore.label', {
          hosts: shown,
          count: hosts.length - HOSTS_SHOWN,
        })
      : shown;
  }

  // The owner's one sandbox for the task: every agent session started after the change reads it.
  function sandboxItem(): MenuItem {
    const cur = sandbox.value;
    const noAccess = cur.access === 'off';
    const needsAccess = noAccess
      ? t('space.ade.taskLaunch.sandbox.networkNeedsAccess.hint')
      : undefined;
    const editHosts = (): void => sandboxStore.editHosts(toValue(taskId));
    const option = (access: LaunchSandbox['access']) => ({
      type: 'option' as const,
      id: `ade-task-launch-sandbox-${access}`,
      value: access,
      label:
        access === 'off'
          ? t('common.off.status')
          : t(`space.ade.taskLaunch.sandbox.${access}.label`),
      run: () => void setSandbox({ ...cur, access }),
    });
    const network = (net: LaunchSandbox['network'], run: () => void, detail?: string) => ({
      type: 'option' as const,
      id: `ade-task-launch-sandbox-network-${net}`,
      value: net,
      label: t(NETWORK_LABEL[net]),
      detail,
      disabled: noAccess,
      hint: needsAccess,
      run,
    });
    return {
      type: 'submenu',
      id: 'ade-task-launch-sandbox',
      label: t('space.ade.taskLaunch.sandbox.label'),
      icon: 'shield',
      items: [
        {
          type: 'radio',
          id: 'ade-task-launch-sandbox-access',
          value: cur.access,
          items: [option('off'), option('read'), option('write')],
        },
        { type: 'separator' },
        {
          type: 'checkbox',
          id: 'ade-task-launch-sandbox-harden',
          label: t('space.ade.taskLaunch.sandbox.harden.label'),
          checked: cur.harden,
          disabled: noAccess,
          run: () => void setSandbox({ ...cur, harden: !cur.harden }),
        },
        { type: 'separator' },
        { type: 'label', label: t('common.field.network.label') },
        {
          type: 'radio',
          id: 'ade-task-launch-sandbox-network',
          value: cur.network,
          items: [
            network('on', () => void setSandbox({ ...cur, network: 'on' })),
            network('off', () => void setSandbox({ ...cur, network: 'off' })),
            network(
              'allowlist',
              () =>
                cur.hosts.length === 0
                  ? editHosts()
                  : void setSandbox({ ...cur, network: 'allowlist' }),
              hostsDetail(cur.hosts),
            ),
          ],
        },
        {
          type: 'item',
          id: 'ade-task-launch-sandbox-hosts',
          label: t('space.ade.taskLaunch.sandbox.editHosts.label'),
          icon: 'edit',
          disabled: noAccess,
          hint: needsAccess,
          run: editHosts,
        },
      ],
    };
  }

  function items(): MenuItem[] {
    return [...launchItems(), { type: 'separator' }, sandboxItem()];
  }

  function launchItems(): MenuItem[] {
    const rows = targets.value;
    const choose = providers.value.length > 1;
    const first = rows[0];
    if (rows.length > 1) {
      const terminals = rows.map((x) => terminalItem(x, where(x)));
      const agents: MenuItem[] = choose
        ? providers.value.map((p) => ({
            type: 'submenu',
            id: `ade-task-launch-provider-${p.id}`,
            label: agentLabelOf(p.productLabel),
            icon: 'robot',
            items: rows.map((x) => agentItem(x, where(x), p.id)),
          }))
        : [
            { type: 'label', label: agentLabelOf(info.value.productLabel) },
            ...rows.map((x) => agentItem(x, where(x))),
          ];
      return [
        { type: 'label', label: t('common.module.terminal.label') },
        ...terminals,
        { type: 'separator' },
        ...agents,
      ];
    }
    if (!first) return [];
    const terminal = terminalItem(first, t('common.module.terminal.label'));
    return choose
      ? [
          terminal,
          ...providers.value.map((p) => agentItem(first, agentLabelOf(p.productLabel), p.id)),
        ]
      : [terminal, agentItem(first, agentLabelOf(info.value.productLabel))];
  }

  return { usable, items };
}
