import { useQueryClient } from '@tanstack/vue-query';
import { t } from '@theme/i18n';
import { errorText } from '@workbench/bridge/codedError';
import { useConfirmDialogStore } from '@workbench/state/confirmDialog';
import { defineStore } from 'pinia';
import { reactive, ref } from 'vue';
import type { RebaseAct } from '../board/rebaseActions';
import { previewPlain } from '../board/runMessage';
import {
  changeBaseSpec,
  type DialogSpec,
  mergeSpec,
  mergeVars,
  rebaseSpec,
  sessionSpec,
  startSpec,
} from '../dialog/compose';
import { deleteAnyway, type FlowDeps, requestArchive, sendDialog } from '../dialog/flow';
import { adeTurns } from '../dialog/turnWatch';
import { useDialogCtx } from '../dialog/useDialogCtx';
import { useLaunchOpener } from '../dialog/useLaunchOpener';
import {
  adePromptPreviewOptions,
  useAbortRebase,
  useArchiveRisk,
  useArchiveTask,
  useAskOrchestrator,
  useBeginMerge,
  useEndMerge,
  useLaunchStep,
  useRecordMerge,
  useSend,
  useSetBranchBase,
  useStartBranch,
} from '../queries';
import type { BaseChoice } from '../wire';
import { useAdeBoardUiStore } from './adeBoardUi';
import { useAdeOpsStore } from './adeOps';
import { useAdeTaskFailuresStore } from './adeTaskFailures';
import { useRepoGate } from './useRepoGate';
import { useServicesGate } from './useServicesGate';
import { useSetupWait } from './useSetupWait';

// The Claude dialog: which is open, its edits and in-flight work; every opener goes through here,
// so delivery rules live once.
export const useAdeDialogsStore = defineStore('adeDialogs', () => {
  const ui = useAdeBoardUiStore();
  const failures = useAdeTaskFailuresStore();
  const ops = useAdeOpsStore();
  const ctx = useDialogCtx();
  const launchOpener = useLaunchOpener();
  const confirmDialog = useConfirmDialogStore();
  const { retryAfterRepo } = useRepoGate();
  const { ensureServices } = useServicesGate();

  const spec = ref<DialogSpec | null>(null);
  /** `null` = the unedited template. */
  const msg = ref<string | null>(null);
  const push = ref(false);
  const override = ref(false);
  const autostash = ref(false);
  const error = ref('');
  const abortTarget = ref<{ branchId: string; name: string } | null>(null);
  /** In-flight work: `rebase:<branch>`, `merge:<branch>:<target>`, `archive:<task>`. */
  const pending = reactive(new Set<string>());

  const sendM = useSend();
  const startM = useStartBranch();
  const stepM = useLaunchStep();
  const askM = useAskOrchestrator();
  const baseM = useSetBranchBase();
  const abortM = useAbortRebase();
  const mergeM = useRecordMerge();
  const beginMergeM = useBeginMerge();
  const endMergeM = useEndMerge();
  const queryClient = useQueryClient();
  const riskM = useArchiveRisk();
  const archiveM = useArchiveTask();

  // A launch refused behind a running prepare script retries until the worktree is ready.
  const setupWait = useSetupWait(() => send());
  const waitingSetup = setupWait.waiting;

  function open(next: DialogSpec): void {
    setupWait.stop();
    spec.value = next;
    msg.value = null;
    push.value = false;
    override.value = false;
    autostash.value = false;
    error.value = '';
  }

  function close(): void {
    setupWait.stop();
    spec.value = null;
  }

  function deps(): FlowDeps | null {
    const c = ctx.value;
    if (!c) return null;
    return {
      ctx: c,
      launch: {
        send: (a) => sendM.mutateAsync(a),
        startBranch: (a) => startM.mutateAsync(a),
        launchStep: (a) => retryAfterRepo(a.taskId, () => stepM.mutateAsync(a)),
        ...launchOpener.deps,
      },
      turns: { watch: adeTurns.watch },
      ask: (a) => askM.mutateAsync(a),
      setBranchBase: (a) => baseM.mutateAsync(a),
      recordMerge: (a) => mergeM.mutateAsync(a),
      beginMerge: (a) => beginMergeM.mutateAsync(a),
      endMerge: (a) => endMergeM.mutateAsync(a),
      // The dialog's own preview query holds the same key, so this is a cache read.
      mergePrompt: async (sp, withPush) => {
        const v = mergeVars(c, sp, withPush);
        if (!v) return '';
        const r = await queryClient.fetchQuery(adePromptPreviewOptions('ade.merge.prompt', v));
        return previewPlain(r.parts);
      },
      // Background: the dialog closes at once; the op's chip shows progress and a failure toasts.
      archiveTask: (a) => {
        ops.run(
          {
            id: `archive:${a.taskId}`,
            kind: 'archive',
            taskId: a.taskId,
          },
          () => archiveM.mutateAsync(a),
        );
        return Promise.resolve();
      },
      archiveRisk: (a) => riskM.mutateAsync(a),
      confirmArchive: (taskId) =>
        confirmDialog.confirm({
          tone: 'danger',
          title: t('space.ade.archiveConfirm.title'),
          message: t('space.ade.archiveConfirm.body', { title: c.taskTitle(taskId) }),
          confirmLabel: t('space.common.archive.label'),
        }),
      pending: { add: (k) => pending.add(k), remove: (k) => pending.delete(k) },
      setError: (m) => {
        setupWait.stop();
        error.value = m;
      },
      waitForSetup: () => {
        error.value = '';
        setupWait.start();
      },
      setActionError: (taskId, m) => {
        failures.actionError[taskId] = m;
      },
      closeDialog: close,
      openDialog: open,
      opened: (e) => ui.openSession(e),
    };
  }

  async function send(): Promise<void> {
    const d = deps();
    if (d && spec.value) {
      error.value = '';
      await sendDialog(d, spec.value, {
        msg: msg.value,
        push: push.value,
        override: override.value,
        autostash: autostash.value,
        preview: null,
        mergePrompt: '',
      });
    }
  }

  async function discardAnyway(): Promise<void> {
    const d = deps();
    if (d && spec.value) await deleteAnyway(d, spec.value);
  }

  async function archive(taskId: string): Promise<void> {
    const d = deps();
    if (!d) return;
    delete failures.actionError[taskId];
    await requestArchive(d, taskId);
  }

  function act(a: RebaseAct): void {
    const c = ctx.value;
    if (a.kind === 'abortRebase') {
      abortTarget.value = {
        branchId: a.branchId,
        name: c?.graph.byBranch.get(a.branchId)?.name ?? '',
      };
    } else if (c) open(a.kind === 'changeBase' ? changeBaseSpec(c, a) : rebaseSpec(c, a));
  }

  async function confirmAbort(): Promise<string | null> {
    const t = abortTarget.value;
    if (!t) return null;
    try {
      await abortM.mutateAsync({ branchId: t.branchId });
      return null;
    } catch (err) {
      return errorText(err);
    }
  }

  /** Base picker's choice; the edited prompt no longer fits it. */
  function pickBase(choice: BaseChoice): void {
    if (!spec.value) return;
    spec.value = { ...spec.value, onto: choice };
    msg.value = null;
  }

  function merge(branchId: string, target: string): void {
    const c = ctx.value;
    if (c) open(mergeSpec(c, branchId, target));
  }

  async function session(taskId: string): Promise<void> {
    const c = ctx.value;
    if (c && (await ensureServices(taskId))) open(sessionSpec(c, taskId));
  }

  async function start(branchId: string): Promise<void> {
    const taskId = ctx.value?.graph.byBranch.get(branchId)?.taskId ?? '';
    if (await ensureServices(taskId)) open(startSpec(branchId));
  }

  function pick(branchId: string, choice: string): void {
    const s = spec.value;
    if (!s) return;
    spec.value = {
      ...s,
      targets: s.targets.map((t) => (t.branchId === branchId ? { ...t, choice } : t)),
    };
  }

  return {
    spec,
    msg,
    push,
    override,
    autostash,
    abortTarget,
    error,
    waitingSetup,
    pending,
    ctx,
    close,
    send,
    discardAnyway,
    archive,
    act,
    confirmAbort,
    pickBase,
    merge,
    session,
    start,
    pick,
  };
});
