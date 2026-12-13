import { t } from '@theme/i18n';
import type { Artifact, Task, TimelineEvent as TaskEvent, TrackedUpdate } from '../wire';
import { eventLine } from './timelineLine';

export interface TimelineEvent {
  key: string;
  type: 'created' | 'branch' | 'artifact' | TaskEvent['kind'] | 'update';
  at: number;
  label: string;
  url: string;
  sessionId: string;
  /** Set on a task record. */
  record?: TaskEvent;
  /** Set on a tracked update. */
  update?: TrackedUpdate;
}

export interface TimelineBranch {
  id: string;
  name: string;
  addedAt: number;
}

/** Props of the Activity tab and its chain. */
export interface ActivityProps {
  task: Task;
  branches: readonly TimelineBranch[];
  readonly?: boolean;
  /** False while mounted but hidden: the disk and artifacts queries pause, then refetch when
   * shown. */
  active?: boolean;
}

/** Task events, branches and artifacts as chain events; `branches` is empty while Show all is off.
 * Detected artifacts have no real time.
 * Unsorted; `taskChain` orders them. */
export function timelineEvents(
  task: Task,
  branches: readonly TimelineBranch[],
  artifacts: readonly Artifact[],
  records: readonly TaskEvent[],
): TimelineEvent[] {
  const out: TimelineEvent[] = [
    {
      key: 'created',
      type: 'created',
      at: task.createdAt,
      label: t('space.ade.details.timeline.created.label'),
      url: '',
      sessionId: '',
    },
  ];
  for (const b of branches) {
    out.push({
      key: `branch:${b.id}`,
      type: 'branch',
      at: b.addedAt,
      label: t('space.ade.details.timeline.branch.label', {
        name: b.name || t('common.field.branch.label'),
      }),
      url: '',
      sessionId: '',
    });
  }
  for (const a of artifacts) {
    if (a.id === '') continue;
    out.push({
      key: `artifact:${a.id}`,
      type: 'artifact',
      at: a.createdAt,
      label: t('space.ade.details.timeline.artifact.label', { title: a.title || a.ref || a.url }),
      url: a.url,
      sessionId: a.sessionId,
    });
  }
  for (const r of records) {
    out.push({
      key: `record:${r.id}`,
      type: r.kind,
      at: r.at,
      label: eventLine(r),
      url: '',
      sessionId: r.actor.sessionId ?? '',
      record: r,
    });
  }
  return out;
}

/** Unseen tracked updates as chain events; always shown, not behind the Timeline toggle. */
export function updateEvents(
  updates: readonly TrackedUpdate[],
  describe: (u: TrackedUpdate) => string,
): TimelineEvent[] {
  return updates.map((u) => ({
    key: `update:${u.itemKey}`,
    type: 'update',
    at: u.observedAt,
    label: describe(u),
    url: '',
    sessionId: '',
    update: u,
  }));
}
