import { withTuiActivity } from '@ade/activity';
import { type BranchTag, branchTag, type TaskAction, tagLabel, taskCell } from '@ade/board/actions';
import { buildBranchGraph, isDraft } from '@ade/board/branchGraph';
import { buildCalendar, type Calendar } from '@ade/board/calendar';
import { taskTitle } from '@ade/board/labels';
import { buildNeedsYou, isAsk, type NeedsItem } from '@ade/board/needsYou';
import { buildTaskProgress, type TaskProgress } from '@ade/board/progress';
import { shelfOf, type TaskShelf } from '@ade/board/shelf';
import { blocked as isBlocked, type StatusLabel, statusOf } from '@ade/board/status';
import { buildStepBlocks, type StepBlock } from '@ade/board/stepBlocks';
import { type StepMoves, stepMoves } from '@ade/board/stepMoves';
import { type TaskSessions, taskSessionsOf } from '@ade/board/taskSessions';
import { buildTimeline, entryMeta, type TimelineEntry } from '@ade/board/timeline';
import { localIso, localIsoOfMs } from '@ade/localDay';
import {
  useBoard,
  useChangeRequests,
  useRepoNames,
  useSessions,
  useWorkflows,
} from '@ade/readQueries';
import { runStateLabel } from '@ade/runState';
import {
  byRunningOrder,
  type SessionLookup,
  type SessionView,
  sessionView,
} from '@ade/sessions/sessionView';
import type { Branch, ChangeRequest, RepoState, Run, Task, Workflow } from '@ade/wire';
import { type Hue, hueOfSlot } from '@theme/colour';
import { t } from '@theme/i18n';
import { createSharedComposable, useIntervalFn } from '@vueuse/core';
import { useAgentInfo } from '@workbench/agent/agentInfo';
import { useApprovals } from '@workbench/approvals/approvalsQueries';
import { TIMING } from '@workbench/behaviour/timing';
import { computed, ref } from 'vue';
import { useAgentSessionsStore } from './agentSessions';
import { type PhoneBand, phoneBands } from './phonePlan';
import { usePlanSettings } from './usePlanSettings';

export interface PhoneBranch {
  id: string;
  name: string;
  repo: string;
  tag: BranchTag;
  tagText: string;
  ahead: number;
  behind: number;
  dirty: number;
  pr: ChangeRequest | null;
}

export interface PhoneRunLine {
  state: Run['state'];
  label: string;
  startedAt: number | null;
  finishedAt: number | null;
  reason: string;
}

export interface PhoneTask {
  task: Task;
  /** Has live children. */
  orchestrator: boolean;
  title: string;
  hue: Hue;
  progress: TaskProgress;
  status: StatusLabel;
  blocked: boolean;
  blocks: StepBlock[];
  attention: string;
  /** Every wait of the task, most urgent first. */
  waits: NeedsItem[];
  repos: string[];
  action: TaskAction | null;
  moves: StepMoves;
  sessions: TaskSessions | null;
  sessionViews: SessionView[];
  run: PhoneRunLine | null;
  jira: string;
  branches: PhoneBranch[];
  shelf: TaskShelf;
  /** The Plan's placement; null for a task on a shelf. */
  entry: TimelineEntry | null;
  /** Span and date past the week, as the desktop card shows it. */
  meta: string;
  /** Label of the band the task sits in; '' when it sits on a shelf. */
  bandLabel: string;
  workflow: Workflow | null;
}

/** Newest step run of a task: rebase and review runs sit outside its workflow. */
function runLine(runs: readonly Run[]): PhoneRunLine | null {
  const step = runs.filter((r) => r.purpose === '');
  const newest = step.reduce<Run | null>(
    (best, r) => (!best || (r.startedAt ?? 0) >= (best.startedAt ?? 0) ? r : best),
    null,
  );
  if (!newest) return null;
  const failed = newest.state === 'failed' || newest.state === 'stuck';
  return {
    state: newest.state,
    label: runStateLabel(newest.state),
    startedAt: newest.startedAt,
    finishedAt: newest.finishedAt,
    reason: failed ? (newest.outcome?.reason ?? '') : '',
  };
}

/** Derived from the cached read queries; one instance serves every screen. The Plan comes from the
 * desktop's own `buildTimeline`, so order, bands and labels match the computer. */
export const usePhoneBoard = createSharedComposable(() => {
  const board = useBoard();
  const sessionsQuery = useSessions();
  const workflowsQuery = useWorkflows();
  const approvals = useApprovals();
  const repoNames = useRepoNames();
  const agent = useAgentSessionsStore();
  const changeRequests = useChangeRequests();
  const planSettings = usePlanSettings();
  const { info } = useAgentInfo();

  const nowMs = ref(Date.now());
  useIntervalFn(() => {
    nowMs.value = Date.now();
  }, TIMING.pollSlow);

  const sessions = computed(() =>
    withTuiActivity(sessionsQuery.data.value?.sessions ?? [], agent.activity),
  );

  function repoLabel(codeRepoId: string): string {
    const repo = repoNames.data.value?.repos.find((r) => r.codeRepoId === codeRepoId);
    return repo?.nickname || repo?.name || codeRepoId;
  }

  const model = computed(() => {
    const b = board.data.value;
    if (!b) return null;
    const today = localIso(new Date(nowMs.value));
    const settings = planSettings.settings.value;
    const view = buildTimeline({
      board: b,
      history: [],
      settings,
      today,
      localDayOf: localIsoOfMs,
      repoLabel,
      showAllItems: true,
      showHistory: false,
    });
    const cal: Calendar = buildCalendar(today, settings);
    const bandOf = new Map<string, PhoneBand>();
    const bands = phoneBands(view, settings.workdayHours);
    for (const band of bands) for (const id of band.taskIds) bandOf.set(id, band);

    const workflows = new Map<string, Workflow>();
    for (const entry of workflowsQuery.data.value?.workflows ?? []) {
      if (entry.workflow) workflows.set(entry.workflow.id, entry.workflow);
    }
    const branchById = new Map<string, Branch>(b.branches.map((br) => [br.id, br]));
    const input = (task: Task) => ({
      task,
      workflow: task.workflow ?? workflows.get(task.workflowId) ?? null,
      branch: (id: string) => branchById.get(id),
      repoNick: repoLabel,
    });
    const progress = new Map(b.tasks.map((x) => [x.id, buildTaskProgress(input(x))]));
    const graph = buildBranchGraph(b);
    const lookup: SessionLookup = {
      task: (id) => b.tasks.find((x) => x.id === id),
      branch: (id) => branchById.get(id),
      repoLabel,
      workflow: (id) => workflows.get(id),
      headlessLabel: info.value.headlessLabel,
    };
    const mainName = new Map(b.repos.map((r) => [r.codeRepoId, r.mainName]));
    const prs = changeRequests.data.value?.branches ?? {};
    const needs = buildNeedsYou({
      board: b,
      sessions: sessions.value,
      changeRequests: prs,
      approvalTaskIds: new Set((approvals.data.value ?? []).map((x) => x.origin.task)),
      nowMs: nowMs.value,
    });

    const cards = new Map<string, PhoneTask>();
    const parents = new Set(b.tasks.map((x) => x.parentId).filter(Boolean));
    for (const task of b.tasks) {
      const taskProgress = progress.get(task.id) as TaskProgress;
      const branches = task.branchIds.flatMap((id) => branchById.get(id) ?? []);
      const i = input(task);
      const status = statusOf(task);
      const blocked = isBlocked(task, taskProgress, branches);
      const taskSessions = sessions.value.filter((s) => s.taskId === task.id);
      const blocks = buildStepBlocks(taskProgress, i.workflow);
      const entry = view.entries.get(task.id) ?? null;
      cards.set(task.id, {
        task,
        orchestrator: parents.has(task.id),
        title: taskTitle(task, branches[0], ''),
        hue: hueOfSlot(task.color),
        progress: taskProgress,
        status,
        blocked,
        blocks,
        attention: needs.find((n) => n.taskId === task.id && isAsk(n))?.what ?? '',
        waits: needs.filter((n) => n.taskId === task.id),
        repos: [...new Set(branches.map((br) => repoLabel(br.codeRepoId)))],
        action:
          taskCell({
            task,
            progress: taskProgress,
            status,
            blocked,
            branches,
            sessions: taskSessions,
          })?.action ?? null,
        moves: stepMoves(
          blocks,
          taskProgress.finished ? 'done' : (taskProgress.step?.id ?? task.entryStepId),
          task.runs,
        ),
        sessions: taskSessionsOf(taskSessions),
        sessionViews: [...taskSessions].sort(byRunningOrder).map((s) => sessionView(s, lookup)),
        run: runLine(task.runs),
        jira: task.jira?.key ?? '',
        branches: branches.map((br) => {
          const tag = branchTag({
            branch: br,
            graph,
            plan: b.plan,
            after: view.after,
            nowMs: nowMs.value,
            hadSession: sessions.value.some((x) => x.branchId === br.id),
            mainName: mainName.get(br.codeRepoId) ?? '',
            runs: task.runs,
          });
          return {
            id: br.id,
            name: isDraft(br) ? t('common.newBranch.label') : br.name,
            repo: repoLabel(br.codeRepoId),
            tag,
            tagText: tagLabel(tag, nowMs.value),
            ahead: br.ahead,
            behind: br.behind,
            dirty: br.dirty.length,
            pr: prs[br.id] ?? null,
          };
        }),
        shelf: shelfOf(b, task.id),
        entry,
        meta: entry ? entryMeta(cal, entry) : '',
        bandLabel: bandOf.get(task.id)?.label ?? '',
        workflow: i.workflow,
      });
    }

    const groups = bands.map((band) => ({
      band,
      tasks: band.taskIds.flatMap((id) => cards.get(id) ?? []),
    }));
    const repoStates: RepoState[] = b.repos;

    return { needs, cards, groups, today, repoStates, view };
  });

  return {
    model,
    repoLabel,
    boardQuery: board,
    settingsQuery: planSettings.query,
    nowMs,
  };
});
