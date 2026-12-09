import { useCopy } from '@workbench/behaviour/clipboard';
import { errorText } from '@workbench/bridge/codedError';
import { type MenuItem, useContextMenuStore } from '@workbench/state/contextMenu';
import { type MaybeRefOrGetter, toValue } from 'vue';
import { control } from '../../../bridge/control';
import { useProjectOptions } from '../../../repo/state/projectOptions';
import { useRunAutomation } from '../automation/useRunAutomation';
import { changeBaseChoices } from '../board/changeBase';
import { movePlanArgs } from '../board/dropPlan';
import {
  type TaskMenuCmd,
  type TaskMenuEntry,
  type TaskMenuItem,
  type TaskSubEntry,
  taskMenuModel,
} from '../board/menu';
import { taskPatch } from '../board/panelFacts';
import { reviewChoices } from '../board/reviewCode';
import { shelfIds } from '../board/shelf';
import { useTaskFileLaunchers } from '../files/useTaskFiles';
import { useHostLabels } from '../hostLabels';
import { useSwitchWorkflow } from '../panel/useSwitchWorkflow';
import { useAddTaskRepo } from '../queries';
import { useReviewCode } from '../review/useReviewCode';
import { useTaskAction } from '../run/useTaskAction';
import { useSessionViews } from '../sessions/useSessionViews';
import { useAdeBoardUiStore } from '../state/adeBoardUi';
import { useAdeDialogsStore } from '../state/adeDialogs';
import { useAdeOpsStore } from '../state/adeOps';
import { useAdeStageDialogStore } from '../state/adeStageDialog';
import { useAdeTaskFailuresStore } from '../state/adeTaskFailures';
import { type CardModel, usePlanModel } from './usePlanModel';
import { useTaskWrites } from './useTaskWrites';

/** The card box is not focusable; its header is. */
function focusable(el: Element): HTMLElement | null {
  if (!(el instanceof HTMLElement)) return null;
  return el.querySelector<HTMLElement>('[data-testid="ade-card-head"]') ?? el;
}

export function useTaskMenu(card: MaybeRefOrGetter<CardModel>) {
  const ui = useAdeBoardUiStore();
  const failures = useAdeTaskFailuresStore();
  const dialogs = useAdeDialogsStore();
  const ops = useAdeOpsStore();
  const contextMenu = useContextMenuStore();
  const { model, today, sessions } = usePlanModel();
  const { view } = useSessionViews();
  const { perform, startNew } = useTaskAction(card);
  const stage = useAdeStageDialogStore();
  const { setPlan, shelve, stopRun, update } = useTaskWrites();
  const { copy } = useCopy();
  const reviewCode = useReviewCode();
  const automation = useRunAutomation();
  const hostLabels = useHostLabels();
  const addRepo = useAddTaskRepo();
  const launchers = useTaskFileLaunchers();
  const switchWorkflow = useSwitchWorkflow();
  const addRepos = useProjectOptions(() =>
    toValue(card)
      .rows.filter((r) => r.branch.name === '')
      .map((r) => r.branch.codeRepoId),
  );
  let anchor: HTMLElement | null = null;

  function fail(taskId: string, err: unknown): void {
    ui.select(taskId);
    failures.actionError[taskId] = errorText(err);
  }

  async function run(cmd: TaskMenuCmd): Promise<void> {
    const c = toValue(card);
    const taskId = c.task.id;
    delete failures.actionError[taskId];
    try {
      switch (cmd.kind) {
        case 'action':
          return await perform();
        case 'startNew':
          return startNew();
        case 'moveStep':
          return stage.open({ taskId, toStepId: cmd.stepId });
        case 'setStatus':
          await update.mutateAsync({ taskId, patch: taskPatch({ statusId: cmd.statusId }) });
          return;
        case 'stopRuns': {
          const ok = await ops.run({ id: `stopRuns:${taskId}`, kind: 'stopRuns', taskId }, () =>
            Promise.all(
              c.task.runs
                .filter((r) => r.state === 'running' || r.state === 'pending')
                .map((r) => stopRun.mutateAsync({ runId: r.id })),
            ),
          );
          if (!ok) ui.select(taskId);
          return;
        }
        case 'openSession':
          return ui.openSession({
            taskId,
            branchId: cmd.session.branchId,
            sessionId: cmd.session.id,
          });
        case 'showSessions':
          return ui.openSessions(taskId);
        case 'automation':
          return automation.start(cmd.scriptId, taskId);
        case 'plan': {
          const m = model.value;
          if (m)
            await setPlan.mutateAsync(
              movePlanArgs(m.board.plan, today.value, taskId, null, cmd.day),
            );
          return;
        }
        case 'shelve': {
          const m = model.value;
          if (m)
            await shelve.mutateAsync({
              taskId,
              shelf: cmd.shelf,
              beforeId: shelfIds(m.board, cmd.shelf)[0] ?? '',
            });
          return;
        }
        case 'park':
          await update.mutateAsync({
            taskId,
            patch: taskPatch({ kind: cmd.parked ? 'parked' : 'task' }),
          });
          return;
        case 'orchestrator':
          await update.mutateAsync({
            taskId,
            patch: taskPatch({ kind: cmd.on ? 'orchestrator' : 'task' }),
          });
          return;
        case 'makeTask':
          await update.mutateAsync({ taskId, patch: taskPatch({ kind: 'task' }) });
          return;
        case 'link':
          return await control.openExternal(cmd.url);
        case 'copy':
          await copy(cmd.text);
          return;
        case 'review':
          return reviewCode.open(taskId, cmd.branchId, anchor);
        case 'reveal':
          return await control.adeTaskFileReveal(cmd.branchId, '');
        case 'openInEditor':
          return await control.adeTaskFileOpenInEditor(cmd.branchId, '');
        case 'rename':
          ui.rowEdit = { taskId, field: 'title' };
          return;
        case 'estimate':
          ui.rowEdit = { taskId, field: 'estimate' };
          return;
        case 'addRepo':
          await addRepo.mutateAsync({ taskId, codeRepoId: cmd.codeRepoId, base: null });
          return;
        case 'workflow':
          await switchWorkflow.switchTo(taskId, cmd.workflowId);
          return;
        case 'archive':
          return dialogs.archive(taskId);
        case 'changeBase':
          return dialogs.act(cmd.act);
      }
    } catch (err) {
      fail(taskId, err);
    }
  }

  function toItem(e: TaskMenuItem): MenuItem {
    return {
      type: 'item',
      id: e.id,
      label: e.label,
      icon: e.icon,
      disabled: e.disabled,
      hint: e.hint,
      shortcut: e.shortcut,
      danger: e.danger,
      run: () => run(e.cmd),
    };
  }
  function toSub(e: TaskSubEntry): MenuItem {
    if (!('type' in e)) return toItem(e);
    return {
      type: 'radio',
      id: e.id,
      value: e.value,
      items: e.items.map((o) => ({
        type: 'option',
        id: o.id,
        value: o.value,
        label: o.label,
        disabled: o.disabled,
        hint: o.hint,
        run: () => run(o.cmd),
      })),
    };
  }
  function toMenu(e: TaskMenuEntry): MenuItem {
    if (e.type === 'item') return toItem(e);
    if (e.type === 'submenu')
      return { type: 'submenu', id: e.id, label: e.label, items: e.items.map(toSub) };
    return e;
  }

  function items(): MenuItem[] | null {
    const m = model.value;
    const c = toValue(card);
    if (!m) return null;
    return taskMenuModel({
      card: c,
      sessions: sessions.value.filter((s) => s.taskId === c.task.id),
      sessionLabel: (s) => view(s).tabName,
      plan: m.board.plan,
      statuses: m.board.statuses,
      cal: m.cal,
      archivePending:
        dialogs.pending.has(`archive:${c.task.id}`) ||
        ops.forTask(c.task.id).some((o) => o.kind === 'archive'),
      automations: automation.items(),
      hostLabel:
        hostLabels.infoOf(c.task.hostLink?.provider ?? '')?.label ?? hostLabels.labels.value,
      addRepos: addRepos.options.value.map((o) => ({ id: o.value, label: o.label })),
      workflows: switchWorkflow.options.value,
      launchers: launchers.data.value ?? null,
      choices: reviewChoices(c, m.view.graph),
      baseChoices: changeBaseChoices(c, {
        graph: m.view.graph,
        after: m.view.after,
        board: m.board,
      }),
    }).map(toMenu);
  }

  function open(ev: MouseEvent): void {
    const list = items();
    if (!list) return;
    ev.preventDefault();
    ev.stopPropagation();
    anchor = ev.currentTarget instanceof Element ? focusable(ev.currentTarget) : null;
    ui.select(toValue(card).task.id);
    contextMenu.openContextMenu(ev, list);
  }

  function openAt(el: Element): void {
    const list = items();
    if (!list) return;
    anchor = focusable(el);
    ui.select(toValue(card).task.id);
    const r = el.getBoundingClientRect();
    contextMenu.openContextMenuAt(r.left, r.bottom, list);
  }

  return { open, openAt };
}
