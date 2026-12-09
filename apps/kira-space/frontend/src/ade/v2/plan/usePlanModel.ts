import type { AgentActivity } from '@shared/domain/agent';
import { replaceEqualDeep } from '@tanstack/vue-query';
import { type Hue, hueOfSlot } from '@theme/colour';
import { t } from '@theme/i18n';
import { createSharedComposable, useIntervalFn } from '@vueuse/core';
import { TIMING } from '@workbench/behaviour/timing';
import { computed, ref, watch } from 'vue';
import { useRepos } from '../../../repo/state/reposQueries';
import { useCodeReposStore } from '../../../state/coderepos';
import { useSettingsStore } from '../../../state/settings';
import { useAgentSessionsStore } from '../../state';
import { withTuiActivity } from '../activity';
import {
  type BranchTag,
  branchTag,
  type TaskAction,
  type TaskCell,
  taskCell,
} from '../board/actions';
import { type BaseMarker, baseMarker } from '../board/baseMarker';
import { isDraft } from '../board/branchGraph';
import {
  buildCalendar,
  type Calendar,
  dateParts,
  dayLabel,
  LATER,
  monthLabel,
} from '../board/calendar';
import { isWorkKind } from '../board/kind';
import { type BranchLine2, branchLine2, taskTitle } from '../board/labels';
import { buildNeedsYou, type NeedsItem, type NeedsKind } from '../board/needsYou';
import {
  type BranchProgress,
  type BranchSegState,
  branchProgress,
  buildTaskProgress,
  type ProgressTipRow,
  type TaskProgress,
} from '../board/progress';
import { shelfOf, type TaskShelf } from '../board/shelf';
import { blocked as isBlocked, statusOf } from '../board/status';
import { buildStepBlocks, type StepBlock } from '../board/stepBlocks';
import { type TaskSessions, taskSessionsOf } from '../board/taskSessions';
import {
  buildTimeline,
  type TimelineEntry,
  type TimelineView,
  WINDOW_DAYS,
} from '../board/timeline';
import { localIso, localIsoOfMs } from '../localDay';
import { useBoard, useChangeRequests, useSessions, useWorkflows } from '../queries';
import { useBoardHistory } from '../readQueries';
import { useAdeBoardUiStore } from '../state/adeBoardUi';
import type { Board, Branch, HistoryEntry, Session, Task, TaskStatusDef, Workflow } from '../wire';
import { type AttachFact, attachOf } from './attach';
import { cachedProgress, type ProgressCache, reuseModels } from './planModelMemo';

/** Needs-you kinds that put a `!` on a card and row. */
const ASKS: ReadonlySet<NeedsKind> = new Set(['question', 'stuck run']);

export interface BranchRowModel {
  id: string;
  depth: number;
  branch: Branch;
  repo: string;
  base: BaseMarker | null;
  draft: boolean;
  /** Branch name, `New branch` until created. */
  name: string;
  isReview: boolean;
  /** `Forks from main`, or a review item's PR title. */
  context: string;
  tag: BranchTag;
  prog: {
    segs: BranchSegState[];
    label: string;
    tone: BranchProgress['tone'];
    tipRows: ProgressTipRow[];
  } | null;
  /** Nothing for a branch not in any target. */
  chips: Pick<BranchLine2, 'merged' | 'deployed' | 'divider'>;
  /** `''` when the branch needs nothing from the user. */
  attention: string;
  attentionItem: NeedsItem | null;
  attach: AttachFact | null;
  /** 'HEAD' = detached commit; null when it matches the row's own branch. */
  checkedOut: string | null;
}

interface ChildModel {
  id: string;
  title: string;
  status: TaskStatusDef;
  step: string;
  finished: boolean;
}

/** A parent off the board is archived. */
export interface ParentModel {
  id: string;
  title: string;
  archived: boolean;
}

export interface CardModel {
  task: Task;
  entry: TimelineEntry;
  hue: Hue;
  title: string;
  /** Title with no custom name: the Name placeholder. */
  defaultTitle: string;
  progress: TaskProgress;
  /** `null` when none or the file is gone. */
  workflow: Workflow | null;
  blocks: StepBlock[];
  status: TaskStatusDef;
  blocked: boolean;
  tag: TaskCell['tag'] | null;
  /** Which kinds render is `useTaskAction`'s call. */
  action: TaskAction | null;
  /** `3d → Mon 28`: schedule only. */
  meta: string;
  /** Empty when none or equal to the title. */
  issueKey: string;
  repos: string[];
  attention: string;
  attentionItem: NeedsItem | null;
  sessions: TaskSessions | null;
  rows: BranchRowModel[];
  review: boolean;
  parked: boolean;
  orchestrator: boolean;
  parent: ParentModel | null;
  /** Live children of an orchestrator, in board order. */
  children: ChildModel[];
  /** Ids of archived children (History), newest first. */
  archivedChildren: string[];
  /** Plan timeline, or the Later or Backlog shelf. */
  shelf: TaskShelf;
  allMerged: boolean;
}

type NeedsYou = ReturnType<typeof buildNeedsYou>;

interface Ctx {
  board: Board;
  history: readonly HistoryEntry[];
  view: TimelineView;
  cal: Calendar;
  progress: ReadonlyMap<string, TaskProgress>;
  sessions: readonly Session[];
  workflows: ReadonlyMap<string, Workflow>;
  needs: NeedsYou;
  mainName: ReadonlyMap<string, string>;
  prTitle: (branchId: string) => string;
  repoLabel: (codeRepoId: string) => string;
  nowMs: number;
  /** Built once per rebuild: each card looks up by id instead of scanning every list. */
  index: CtxIndex;
}

interface CtxIndex {
  subtasksOf: ReadonlyMap<string, Task[]>;
  archivedSubtasks: ReadonlyMap<string, string[]>;
  /** First asking item per branch and per task. */
  askByBranch: ReadonlyMap<string, NeedsYou['items'][number]>;
  askByTask: ReadonlyMap<string, NeedsYou['items'][number]>;
  sessionsByTask: ReadonlyMap<string, Session[]>;
  branchesWithSession: ReadonlySet<string>;
}

function pushTo<K, V>(m: Map<K, V[]>, key: K, v: V): void {
  const list = m.get(key);
  if (list) list.push(v);
  else m.set(key, [v]);
}

function buildIndex(
  board: Board,
  history: readonly HistoryEntry[],
  needs: NeedsYou,
  sessions: readonly Session[],
): CtxIndex {
  const subtasksOf = new Map<string, Task[]>();
  for (const x of board.tasks) if (x.parentId) pushTo(subtasksOf, x.parentId, x);
  const archivedSubtasks = new Map<string, string[]>();
  for (const h of history) if (h.parentId) pushTo(archivedSubtasks, h.parentId, h.taskId);
  const askByBranch = new Map<string, NeedsYou['items'][number]>();
  const askByTask = new Map<string, NeedsYou['items'][number]>();
  for (const n of needs.items) {
    if (!ASKS.has(n.kind)) continue;
    if (n.branchId && !askByBranch.has(n.branchId)) askByBranch.set(n.branchId, n);
    if (n.taskId && !askByTask.has(n.taskId)) askByTask.set(n.taskId, n);
  }
  const sessionsByTask = new Map<string, Session[]>();
  const branchesWithSession = new Set<string>();
  for (const x of sessions) {
    pushTo(sessionsByTask, x.taskId, x);
    if (x.branchId) branchesWithSession.add(x.branchId);
  }
  return {
    subtasksOf,
    archivedSubtasks,
    askByBranch,
    askByTask,
    sessionsByTask,
    branchesWithSession,
  };
}

function buildRow(c: Ctx, task: Task, bid: string, depth: number): BranchRowModel {
  const graph = c.view.graph;
  const br = graph.byBranch.get(bid) as Branch;
  const draft = isDraft(br);
  const attn = c.index.askByBranch.get(bid);
  const main = c.mainName.get(br.codeRepoId) ?? '';
  const taskProgress = c.progress.get(task.id);
  const prog = taskProgress ? branchProgress(taskProgress, bid) : null;
  const line2 = branchLine2(br, graph, c.prTitle(bid));
  const context = line2.context;
  return {
    id: bid,
    depth: task.kind === 'review' ? 0 : depth + 1,
    branch: br,
    repo: c.repoLabel(br.codeRepoId),
    base: baseMarker(br, graph, main),
    draft,
    name: draft ? t('common.newBranch.label') : br.name,
    isReview: br.kind === 'review',
    context,
    tag: branchTag({
      branch: br,
      graph,
      plan: c.board.plan,
      after: c.view.after,
      nowMs: c.nowMs,
      hadSession: c.index.branchesWithSession.has(bid),
      mainName: main,
      runs: task.runs,
    }),
    prog: prog
      ? { segs: prog.segments, label: prog.label, tone: prog.tone, tipRows: prog.tipRows }
      : null,
    chips: { merged: line2.merged, deployed: line2.deployed, divider: line2.divider },
    attention: attn?.what ?? '',
    attentionItem: attn ?? null,
    attach: attachOf(br, (id) => {
      const other = graph.byTask.get(id);
      return other ? titleOfTask(c, other) : t('space.ade.board.newTask.label');
    }),
    checkedOut: br.detached && br.detached.head !== br.name ? br.detached.head || 'HEAD' : null,
  };
}

function repoNamesOf(c: Ctx, branches: Branch[]): string[] {
  const names: string[] = [];
  for (const br of branches) {
    const label = c.repoLabel(br.codeRepoId);
    if (!names.includes(label)) names.push(label);
  }
  return names;
}

function cardMeta(c: Ctx, entry: TimelineEntry): string {
  const dated = entry.day !== LATER && entry.day >= WINDOW_DAYS;
  return [
    dated ? `${dayLabel(c.cal, entry.day)} ${monthLabel(dateParts(c.cal, entry.day).month)}` : '',
    entry.days.length > 1 ? `${entry.span}d → ${dayLabel(c.cal, entry.end)}` : '',
  ]
    .filter(Boolean)
    .join(' · ');
}

function titleOfTask(c: Ctx, task: Task): string {
  const first = task.branchIds.map((bid) => c.view.graph.byBranch.get(bid)).find(Boolean);
  return taskTitle(task, first, first ? c.prTitle(first.id) : '');
}

function parentOf(c: Ctx, task: Task): ParentModel | null {
  if (!task.parentId) return null;
  const live = c.view.graph.byTask.get(task.parentId);
  if (live) return { id: live.id, title: titleOfTask(c, live), archived: false };
  return {
    id: task.parentId,
    title: task.parentTitle || t('space.ade.board.newTask.label'),
    archived: task.parentArchived ?? true,
  };
}

function childrenOf(c: Ctx, id: string): ChildModel[] {
  return (c.index.subtasksOf.get(id) ?? []).map((x) => {
    const progress = c.progress.get(x.id) as TaskProgress;
    return {
      id: x.id,
      title: titleOfTask(c, x),
      status: statusOf(x, c.board.statuses),
      step: progress.hasWorkflow ? progress.label : '',
      finished: progress.finished,
    };
  });
}

function buildCard(c: Ctx, id: string): CardModel | null {
  const graph = c.view.graph;
  const entry = c.view.entries.get(id);
  const task = graph.byTask.get(id);
  if (!entry || !task) return null;
  const progress = c.progress.get(id) as TaskProgress;
  const branches = task.branchIds.flatMap((bid) => graph.byBranch.get(bid) ?? []);
  const sessions = c.index.sessionsByTask.get(id) ?? [];
  const status = statusOf(task, c.board.statuses);
  const blocked = isBlocked(task, progress, branches);
  const cell = taskCell({ task, progress, status, blocked, branches, sessions });
  const workflow = task.workflow ?? c.workflows.get(task.workflowId) ?? null;
  const hidden = !isWorkKind(task.kind);
  const first = branches[0];
  const mine = branches.filter((br) => br.kind === 'mine');
  const needsOf = c.index.askByTask.get(id);
  const title = taskTitle(task, first, first ? c.prTitle(first.id) : '');
  const key = task.jira?.key ?? '';
  return {
    task,
    entry,
    hue: hueOfSlot(task.color),
    title,
    defaultTitle: taskTitle({ ...task, title: '' }, first, first ? c.prTitle(first.id) : ''),
    progress,
    workflow,
    blocks: hidden ? [] : buildStepBlocks(progress, workflow),
    status,
    blocked,
    tag: cell?.tag ?? null,
    action: cell?.action ?? null,
    meta: cardMeta(c, entry),
    issueKey: key && key !== title ? key : '',
    repos: repoNamesOf(c, branches),
    attention: needsOf?.what ?? '',
    attentionItem: needsOf ?? null,
    sessions: taskSessionsOf(sessions),
    rows: c.view.branchRows(id).map(({ id: bid, depth }) => buildRow(c, task, bid, depth)),
    review: task.kind === 'review',
    parked: task.kind === 'parked',
    orchestrator: task.kind === 'orchestrator',
    parent: parentOf(c, task),
    children: childrenOf(c, id),
    archivedChildren: c.index.archivedSubtasks.get(id) ?? [],
    shelf: shelfOf(c.board, id),
    allMerged: mine.length > 0 && mine.every((br) => br.mergedIntoMain),
  };
}

function buildPlanModel() {
  const board = useBoard();
  const changeRequests = useChangeRequests();
  const sessionsQuery = useSessions();
  const agentStore = useAgentSessionsStore();
  const workflows = useWorkflows();
  const repos = useRepos();
  const settingsStore = useSettingsStore();
  const codeReposStore = useCodeReposStore();
  const ui = useAdeBoardUiStore();

  // `liveNow` also ticks per second during setup, for the preparing label alone, so setup never
  // rebuilds the whole model.
  const now = ref(new Date());
  const liveNow = ref(now.value);
  useIntervalFn(() => {
    now.value = new Date();
    liveNow.value = now.value;
  }, TIMING.clockTickSlow);
  const setupRunning = computed(
    () => board.data.value?.branches.some((b) => b.setup?.state === 'running') ?? false,
  );
  const secondTick = useIntervalFn(
    () => {
      liveNow.value = new Date();
    },
    TIMING.clockTick,
    { immediate: false },
  );
  watch(
    setupRunning,
    (running) => {
      if (running) secondTick.resume();
      else secondTick.pause();
    },
    { immediate: true },
  );
  const today = computed(() => localIso(now.value));
  // Value-compared key: the store writes on every hook event, but `sessions` rebuilds only when
  // phase or background changes.
  const phaseKey = computed(() =>
    (sessionsQuery.data.value?.sessions ?? [])
      .filter((s) => s.mode === 'tui' && s.state === 'running')
      .map((s) => {
        const a = agentStore.activity.get(s.terminalId);
        return `${s.terminalId}\t${a?.phase ?? ''}\t${a?.background ?? 0}`;
      })
      .join('\n'),
  );
  const sessions = computed(() => {
    const phases = new Map<string, Pick<AgentActivity, 'phase' | 'background'>>();
    for (const line of phaseKey.value.split('\n')) {
      const [terminalId, phase, background] = line.split('\t');
      if (terminalId && phase)
        phases.set(terminalId, {
          phase: phase as AgentActivity['phase'],
          background: Number(background),
        });
    }
    return withTuiActivity(sessionsQuery.data.value?.sessions ?? [], phases);
  });

  function repoLabel(codeRepoId: string): string {
    const cfg = repos.data.value?.repos.find((r) => r.codeRepoId === codeRepoId);
    return (
      cfg?.nickname || cfg?.name || codeReposStore.codeRepoRecord(codeRepoId)?.name || codeRepoId
    );
  }

  const planSettings = computed(() => ({
    ...settingsStore.ade,
    historyDays: ui.historyReach ?? settingsStore.ade.historyDays,
  }));

  const history = useBoardHistory();

  /** Reads board, settings and plan filters, never sessions or selection. */
  const timeline = computed(() => {
    const b = board.data.value;
    if (!b) return null;
    return buildTimeline({
      board: b,
      history: history.value,
      settings: planSettings.value,
      today: today.value,
      localDayOf: localIsoOfMs,
      repoLabel,
      showAllItems: ui.showAllItems,
      showHistory: ui.showHistory,
    });
  });

  const workflowMap = computed(() => {
    const out = new Map<string, Workflow>();
    for (const e of workflows.data.value?.workflows ?? []) {
      if (e.workflow) out.set(e.workflow.id, e.workflow);
    }
    return out;
  });

  const progressCache: ProgressCache = new WeakMap();
  /** An unchanged task and workflow keep the same progress object. */
  const progress = computed(() => {
    const b = board.data.value;
    const out = new Map<string, TaskProgress>();
    if (!b) return out;
    const branches = new Map(b.branches.map((x) => [x.id, x]));
    for (const task of b.tasks) {
      const workflow = task.workflow ?? workflowMap.value.get(task.workflowId) ?? null;
      // Facts progress reads, as one string.
      const facts = task.branchIds
        .map((id) => {
          const br = branches.get(id);
          return `${id}\t${br?.kind}\t${br?.codeRepoId}\t${repoLabel(br?.codeRepoId ?? '')}`;
        })
        .join('\n');
      out.set(
        task.id,
        cachedProgress(progressCache, task, workflow, facts, () =>
          buildTaskProgress({
            task,
            workflow,
            branch: (id) => branches.get(id),
            repoNick: repoLabel,
          }),
        ),
      );
    }
    return out;
  });

  /** Reads board, sessions and progress, never the timeline or cards. */
  const needs = computed(() => {
    const b = board.data.value;
    if (!b) return null;
    return buildNeedsYou({
      board: b,
      sessions: sessions.value,
      progress: progress.value,
      repoNick: repoLabel,
      nowMs: now.value.getTime(),
    });
  });

  const cal = computed(() => buildCalendar(today.value, planSettings.value));

  /** Kept so equal cards keep their identity (`reuseModels`). */
  let shownBefore: ReadonlyMap<string, CardModel> = new Map();
  const extraBefore = new Map<string, CardModel>();

  const model = computed(() => {
    const b = board.data.value;
    const view = timeline.value;
    const needsYou = needs.value;
    if (!b || !view || !needsYou) return null;
    const ctx: Ctx = {
      board: b,
      history: history.value,
      view,
      cal: cal.value,
      progress: progress.value,
      sessions: sessions.value,
      workflows: workflowMap.value,
      needs: needsYou,
      mainName: new Map(b.repos.map((r) => [r.codeRepoId, r.mainName])),
      prTitle: (id) => changeRequests.data.value?.branches[id]?.title ?? '',
      repoLabel,
      nowMs: now.value.getTime(),
      index: buildIndex(b, history.value, needsYou, sessions.value),
    };
    const cards = reuseModels(shownBefore, view.shownTaskIds, (id) => buildCard(ctx, id));
    shownBefore = cards;
    for (const id of extraBefore.keys()) if (!view.graph.byTask.has(id)) extraBefore.delete(id);
    // The panel opens tasks the Plan hides (first-10 cap, repo filter).
    const extra = new Map<string, CardModel | null>();
    const cardFor = (id: string): CardModel | null => {
      const shown = cards.get(id);
      if (shown) return shown;
      if (!extra.has(id)) {
        const built = buildCard(ctx, id);
        const before = extraBefore.get(id);
        const card = built && before ? replaceEqualDeep(before, built) : built;
        if (card) extraBefore.set(id, card);
        extra.set(id, card);
      }
      return extra.get(id) ?? null;
    };
    return {
      board: b,
      view,
      cards,
      cardFor,
      cal: ctx.cal,
      needs: needsYou,
      workflows: workflowMap.value,
    };
  });

  return {
    model,
    needs,
    history,
    view: timeline,
    sessions,
    today,
    now,
    liveNow,
    repoLabel,
    settings: planSettings,
    boardQuery: board,
  };
}

/** One shared instance, so the panel never recomputes the Plan's model. */
export const usePlanModel = createSharedComposable(buildPlanModel);

export type PlanModel = NonNullable<ReturnType<typeof buildPlanModel>['model']['value']>;
