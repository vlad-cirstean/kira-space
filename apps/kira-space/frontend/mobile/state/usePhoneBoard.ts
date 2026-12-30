import { withTuiActivity } from '@ade/activity';
import { type BranchTag, branchTag, tagLabel } from '@ade/board/actions';
import { foldBranchRows, keepShown } from '@ade/board/branchFold';
import { buildBranchGraph, isDraft } from '@ade/board/branchGraph';
import { changeSizeText, pushState, remoteAheadText } from '@ade/board/branchState';
import { buildCalendar, type Calendar } from '@ade/board/calendar';
import { taskTitle } from '@ade/board/labels';
import { buildNeedsYou, isAsk, type NeedsItem } from '@ade/board/needsYou';
import { type SandboxChipModel, sandboxChip } from '@ade/board/sandboxChip';
import { shelfOf, type TaskShelf } from '@ade/board/shelf';
import { type StepLine, stepLineOf } from '@ade/board/stepLine';
import { lastSaidOf, type TaskSessions, taskSessionsOf } from '@ade/board/taskSessions';
import { buildTimeline, entryMeta, type TimelineEntry } from '@ade/board/timeline';
import { localIso, localIsoOfMs } from '@ade/localDay';
import { useBoard, useChangeRequests, useRepoNames, useSessions } from '@ade/readQueries';
import {
  byRecent,
  type SessionLookup,
  type SessionView,
  sessionView,
} from '@ade/sessions/sessionView';
import type { Board, Branch, ChangeRequest, RepoState, Session, Task } from '@ade/wire';
import { type Hue, hueOfSlot } from '@theme/colour';
import { t } from '@theme/i18n';
import { createSharedComposable, useIntervalFn } from '@vueuse/core';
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
  /** Committed change since the base, `''` when none. */
  changes: string;
  /** New commits on the remote branch, `''` when none. */
  remote: string;
  pushed: boolean;
  baseInferred: boolean;
  /** The base branch name, the wire `base`. */
  base: string;
  pr: ChangeRequest | null;
  /** This branch's agent sessions; null for a review task. */
  sessions: TaskSessions | null;
  temp: boolean;
}

export interface PhoneTask {
  task: Task;
  /** Has live children. */
  orchestrator: boolean;
  title: string;
  hue: Hue;
  line: StepLine;
  attention: string;
  /** Every wait of the task, most urgent first. */
  waits: NeedsItem[];
  /** Worktrees no task holds yet that may be this task's. */
  unattached: NonNullable<Board['unattached']>;
  repos: string[];
  sessions: TaskSessions | null;
  /** The own session that spoke last; null when none has. */
  lastSaid: Session | null;
  sessionViews: SessionView[];
  jira: string;
  /** In the desktop's tree order. */
  branches: PhoneBranch[];
  /** `branches` as the folded list shows them. */
  foldBranches: PhoneBranch[];
  foldHidden: number;
  shelf: TaskShelf;
  /** The Plan's placement; null for a task on a shelf. */
  entry: TimelineEntry | null;
  /** Span and date past the week, as the desktop card shows it. */
  meta: string;
  /** Label of the band the task sits in; '' when it sits on a shelf. */
  bandLabel: string;
  /** The owner's sandbox; null when off and no denial. */
  sandbox: SandboxChipModel | null;
}

/** Derived from the cached read queries; one instance serves every screen. The Plan comes from the
 * desktop's own `buildTimeline`, so order, bands and labels match the computer. */
export const usePhoneBoard = createSharedComposable(() => {
  const board = useBoard();
  const sessionsQuery = useSessions();
  const approvals = useApprovals();
  const repoNames = useRepoNames();
  const agent = useAgentSessionsStore();
  const changeRequests = useChangeRequests();
  const planSettings = usePlanSettings();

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
    const bands = phoneBands(view);
    for (const band of bands) for (const id of band.taskIds) bandOf.set(id, band);

    const branchById = new Map<string, Branch>(b.branches.map((br) => [br.id, br]));
    const graph = buildBranchGraph(b);
    const lookup: SessionLookup = {
      task: (id) => b.tasks.find((x) => x.id === id),
      branch: (id) => branchById.get(id),
      repoLabel,
    };
    const mainName = new Map(b.repos.map((r) => [r.codeRepoId, r.mainName]));
    const prs = changeRequests.data.value?.branches ?? {};
    const needs = buildNeedsYou({
      board: b,
      sessions: sessions.value,
      approvalTaskIds: new Set((approvals.data.value ?? []).map((x) => x.origin.task)),
      nowMs: nowMs.value,
    });

    const cards = new Map<string, PhoneTask>();
    const parents = new Set(b.tasks.map((x) => x.parentId).filter(Boolean));
    for (const task of b.tasks) {
      const branches = task.branchIds.flatMap((id) => branchById.get(id) ?? []);
      const line = stepLineOf(task);
      const taskSessions = sessions.value.filter((s) => s.taskId === task.id);
      const entry = view.entries.get(task.id) ?? null;
      const ordered = view.branchRows(task.id).flatMap(({ id, depth }) => {
        const br = branchById.get(id);
        return br ? [{ br, depth }] : [];
      });
      const phoneBranches: PhoneBranch[] = ordered.map(({ br }) => {
        const tag = branchTag({
          branch: br,
          graph,
          plan: b.plan,
          after: view.after,
          nowMs: nowMs.value,
          hadSession: sessions.value.some((x) => x.branchId === br.id),
          mainName: mainName.get(br.codeRepoId) ?? '',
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
          changes: changeSizeText(br.diffStat),
          remote: remoteAheadText(br),
          pushed: pushState(br) === 'pushed',
          baseInferred: br.baseInferred === true,
          base: br.base,
          pr: prs[br.id] ?? null,
          sessions: taskSessionsOf(taskSessions.filter((s) => s.branchId === br.id)),
          temp: br.temp === true,
        };
      });
      const { shown, hidden } = foldBranchRows(
        ordered.map(({ br, depth }, i) => ({
          id: br.id,
          depth,
          temp: br.temp === true,
          keep: keepShown(
            br,
            !!prs[br.id],
            !!phoneBranches[i]?.sessions && phoneBranches[i].sessions.state !== 'none',
          ),
        })),
      );
      const title = taskTitle(task, branches[0], '');
      const key = task.jira?.key ?? '';
      cards.set(task.id, {
        task,
        orchestrator: parents.has(task.id),
        title,
        hue: hueOfSlot(task.color),
        line,
        attention: needs.find((n) => n.taskId === task.id && isAsk(n))?.what ?? '',
        waits: needs.filter((n) => n.taskId === task.id),
        unattached: (b.unattached ?? []).filter((w) => w.candidates.includes(task.id)),
        repos: [...new Set(branches.map((br) => repoLabel(br.codeRepoId)))],
        sessions: taskSessionsOf(taskSessions),
        lastSaid: lastSaidOf(taskSessions),
        sessionViews: [...taskSessions].sort(byRecent).map((s) => sessionView(s, lookup)),
        jira: key && key !== title ? key : '',
        branches: phoneBranches,
        foldBranches: phoneBranches.filter((br) => shown.has(br.id)),
        foldHidden: hidden,
        shelf: shelfOf(b, task.id),
        entry,
        meta: entry ? entryMeta(cal, entry) : '',
        bandLabel: bandOf.get(task.id)?.source.label ?? '',
        sandbox: sandboxChip(task.sandbox, b.sandboxCoverage, task.sandboxDenial),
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
