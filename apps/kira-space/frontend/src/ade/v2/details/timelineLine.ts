import { type MessageKey, t } from '@theme/i18n';
import { denialText } from '../board/sandboxChip';
import type { TimelineActor, TimelineEvent } from '../wire';
import { STEP_MARKS } from './stepMarks';

export function actorLabel(a: TimelineActor): string {
  if (a.name) return a.name;
  if (a.role === 'orchestrator') return t('space.ade.orchestrator.badge.label');
  if (a.role === 'user') return t('common.picker.you.label');
  return t(`space.ade.timeline.actor.${a.role}.label`);
}

const REQUEST_KEYS = {
  rebase: 'space.ade.timeline.kind.kiraRequestRebase.label',
  queue: 'space.ade.timeline.kind.kiraRequestQueue.label',
  changeBase: 'space.ade.timeline.kind.kiraRequestChangeBase.label',
  review: 'space.ade.timeline.kind.kiraRequestReview.label',
  approve: 'space.ade.timeline.kind.kiraRequestApprove.label',
  ciFailed: 'space.ade.timeline.kind.kiraNoticeCiFailed.label',
  changesRequested: 'space.ade.timeline.kind.kiraNoticeChangesRequested.label',
  approved: 'space.ade.timeline.kind.kiraNoticeApproved.label',
  conflicts: 'space.ade.timeline.kind.kiraNoticeConflicts.label',
} as const;

function finishLine(e: TimelineEvent): string {
  if (!e.step) return t('space.ade.timeline.kind.stepFinish.label');
  if (e.decision === 'accept')
    return t('space.ade.timeline.decision.accept.label', { step: e.step });
  if (e.decision === 'skip') return t('space.ade.timeline.decision.skip.label', { step: e.step });
  if (e.outcome === 'failed')
    return t('space.ade.timeline.kind.stepFailed.label', { step: e.step });
  if (e.outcome === 'skipped')
    return t('space.ade.timeline.kind.stepSkipped.label', { step: e.step });
  return t('space.ade.timeline.kind.stepDone.label', { step: e.step });
}

function autoAcceptLine(e: TimelineEvent): string {
  return t('space.ade.timeline.kind.autoCreate.label', { title: e.title ?? '' });
}

function messageLine(e: TimelineEvent): string {
  if (e.request) return t(REQUEST_KEYS[e.request], { branch: e.branch ?? '', count: e.count ?? 0 });
  if (e.finishOf)
    return t('space.ade.timeline.kind.messageFinish.label', { to: e.to ?? '', text: e.text ?? '' });
  return t('space.ade.timeline.kind.message.label', { to: e.to ?? '', text: e.text ?? '' });
}

function sandboxLine(e: TimelineEvent): string {
  if (e.kind === 'sandbox.denied') return denialText({ op: e.op ?? '', target: e.target ?? '' });
  if (e.kind === 'sandbox.set')
    return t('space.ade.timeline.kind.sandboxSet.label', {
      access: e.sandbox?.access ?? 'off',
      network: e.sandbox?.network ?? 'on',
    });
  return t('space.ade.timeline.kind.sandboxAck.label');
}

/** A tool name for display: `mcp__server__tool` shows as `tool (server)`. */
export function toolLabel(name: string): string {
  const m = /^mcp__(.+?)__(.+)$/.exec(name);
  return m ? `${m[2]} (${m[1]})` : name;
}

function sessionLine(e: TimelineEvent): string {
  const who = e.agent || t('space.ade.orchestrator.badge.label');
  switch (e.kind) {
    case 'session.start':
      return t(
        e.resumed
          ? 'space.ade.timeline.kind.sessionResume.label'
          : 'space.ade.timeline.kind.sessionStart.label',
        { who },
      );
    case 'session.finished':
      return e.tool
        ? t('space.ade.timeline.kind.sessionFinishedTool.label', { who, tool: toolLabel(e.tool) })
        : t('space.ade.timeline.kind.sessionFinished.label', { who });
    case 'session.input':
      return t('space.ade.timeline.kind.sessionInput.label', { who });
    case 'session.compact':
      return t(
        e.reminder === 'compact'
          ? 'space.ade.timeline.kind.sessionCompactReminder.label'
          : 'space.ade.timeline.kind.sessionCompact.label',
        { who },
      );
    default:
      if (e.ended === 'crashed')
        return t('space.ade.timeline.kind.sessionCrashed.label', { who, code: e.code ?? 0 });
      return t(
        e.ended === 'exited'
          ? 'space.ade.timeline.kind.sessionEnded.label'
          : 'space.ade.timeline.kind.sessionClosed.label',
        { who },
      );
  }
}

const PR_CHANGE_LINE: Record<string, MessageKey> = {
  closed: 'space.ade.timeline.kind.prClosed.label',
  approved: 'space.ade.timeline.kind.prApproved.label',
  changesRequested: 'space.ade.timeline.kind.prChangesRequested.label',
};

function prLine(e: TimelineEvent): string {
  const branch = e.branch ?? '';
  switch (e.kind) {
    case 'pr.open':
      return t('space.ade.timeline.kind.prOpen.label', { number: e.number ?? 0, branch });
    case 'pr.merge':
      return t('space.ade.timeline.kind.prMerge.label', { number: e.number ?? 0 });
    case 'pr.change':
      return t(PR_CHANGE_LINE[e.status ?? ''] ?? PR_CHANGE_LINE.closed, { number: e.number ?? 0 });
    default:
      return t(
        e.status === 'failed'
          ? 'space.ade.timeline.kind.ciFailed.label'
          : 'space.ade.timeline.kind.ciPassed.label',
        { branch },
      );
  }
}

/** One line per event; the same text on desktop and phone. */
export function eventLine(e: TimelineEvent): string {
  switch (e.kind) {
    case 'steps.set':
      if (e.step)
        return t('space.ade.timeline.kind.substepsSet.label', {
          step: e.step,
          names: (e.steps ?? []).map((s) => s.name).join(', '),
        });
      return t('space.ade.timeline.kind.stepsSet.label', {
        names: (e.steps ?? []).map((s) => s.name).join(', '),
      });
    case 'step.enter':
      return t('space.ade.timeline.kind.stepEnter.label', { step: e.step ?? '' });
    case 'step.finish':
      return finishLine(e);
    case 'step.goto':
      if (e.decision === 'sendBack')
        return t('space.ade.timeline.decision.sendBack.label', { step: e.to ?? '' });
      return e.from
        ? t('space.ade.timeline.kind.stepGotoFrom.label', { from: e.from, to: e.to ?? '' })
        : t('space.ade.timeline.kind.stepGoto.label', { to: e.to ?? '' });
    case 'workflow.pick':
      return t('space.ade.timeline.kind.workflowPick.label', { workflow: e.workflow ?? '' });
    case 'status.set': {
      // Events from before the text field keep their words in `status`.
      const status = e.text || e.status;
      return status
        ? t('space.ade.timeline.kind.statusSet.label', { status })
        : t('space.ade.timeline.kind.statusCleared.label');
    }
    case 'spawn':
      return t('space.ade.timeline.kind.spawn.label', {
        name: e.spawn?.name ?? '',
        agent: [e.spawn?.provider, e.spawn?.model, e.spawn?.effort].filter(Boolean).join(' '),
      });
    case 'restart':
      return t('space.ade.timeline.kind.restart.label', { attempt: e.attempt ?? 1 });
    case 'session.start':
    case 'session.end':
    case 'session.finished':
    case 'session.input':
    case 'session.compact':
      return sessionLine(e);
    case 'reminder.sent':
      return e.reminder === 'sync'
        ? t('space.ade.timeline.kind.reminderSentSync.label')
        : t('space.ade.timeline.kind.reminderSentStep.label', { step: e.step ?? '' });
    case 'pr.open':
    case 'pr.merge':
    case 'pr.change':
    case 'ci.change':
      return prLine(e);
    case 'stop.reminder':
      return e.reminder === 'sync'
        ? t('space.ade.timeline.kind.stopReminderSync.label')
        : t('space.ade.timeline.kind.stopReminderStep.label', { step: e.step ?? '' });
    case 'auto.accept':
      return autoAcceptLine(e);
    case 'push':
      return t('git.op.pushed.announce', {
        branch: e.branch ?? '',
        remote: e.target ?? '',
      });
    case 'kind.change':
      return t('space.ade.timeline.kind.kindChange.label');
    case 'sandbox.denied':
    case 'sandbox.set':
    case 'sandbox.ack':
      return sandboxLine(e);
    case 'divergence':
      return t('space.ade.timeline.decision.divergence.label', { step: e.step ?? '' });
    case 'message':
      return messageLine(e);
  }
}

const ICONS: Record<'created' | 'branch' | 'artifact' | TimelineEvent['kind'], string> = {
  created: 'add',
  branch: 'git-branch',
  artifact: 'link',
  'steps.set': 'list-ordered',
  'step.enter': 'arrow-right',
  'step.goto': 'arrow-swap',
  'step.finish': 'check',
  'workflow.pick': 'type-hierarchy',
  'status.set': 'tag',
  divergence: 'git-compare',
  spawn: 'rocket',
  restart: 'refresh',
  'stop.reminder': 'bell',
  'auto.accept': 'check-all',
  'kind.change': 'git-pull-request',
  push: 'cloud-upload',
  'sandbox.denied': 'shield',
  'sandbox.set': 'shield',
  'sandbox.ack': 'check',
  message: 'mail',
  'session.start': 'play',
  'session.end': 'debug-stop',
  'session.finished': 'pass',
  'session.input': 'question',
  'session.compact': 'fold',
  'reminder.sent': 'bell',
  'pr.open': 'git-pull-request',
  'pr.merge': 'git-merge',
  'pr.change': 'git-pull-request',
  'ci.change': 'pass',
};

/** Codicon of one event; a failed step, failed CI change or crashed session reads as an error. */
export function eventIcon(
  type: keyof typeof ICONS,
  record?: Pick<TimelineEvent, 'outcome' | 'status' | 'ended'>,
): string {
  if (type === 'step.finish' && record?.outcome) return STEP_MARKS[record.outcome].icon;
  if (record?.status === 'failed' || record?.ended === 'crashed') return 'error';
  return ICONS[type];
}
