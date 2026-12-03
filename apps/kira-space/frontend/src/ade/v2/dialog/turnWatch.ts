import type { AgentEvent } from '@shared/domain/agent';

// Completion detection for a delivered prompt: `UserPromptSubmit` starts a turn, `Stop` ends it
// even when a wake tool leaves the session `waiting`. Pure.

export type TurnOutcome = 'stop' | 'ended';

export interface TurnWatch {
  done: Promise<TurnOutcome>;
  /** Detaches with no resolution; for a delivery that fails before any turn starts. */
  cancel: () => void;
}

interface WatchEntry {
  terminalId: string;
  /** Armed `true` before `Send` to a running session, ignoring a `Stop` from the turn already
   * running; a launch arms `false`. */
  submitted: boolean;
  liveSeen: boolean;
  resolve: (outcome: TurnOutcome) => void;
  /** Called once, when this watch's own prompt submits. */
  onSubmit?: () => void;
}

export function createTurnWatcher(): {
  watch: (terminalId: string, opts: { requireSubmit: boolean; onSubmit?: () => void }) => TurnWatch;
  onEvent: (event: AgentEvent) => void;
  onLive: (terminalIds: readonly string[]) => void;
} {
  const watches = new Map<number, WatchEntry>();
  let nextId = 0;

  function watch(
    terminalId: string,
    opts: { requireSubmit: boolean; onSubmit?: () => void },
  ): TurnWatch {
    const id = nextId++;
    let resolveFn: (outcome: TurnOutcome) => void = () => {};
    const done = new Promise<TurnOutcome>((resolve) => {
      resolveFn = resolve;
    });
    watches.set(id, {
      terminalId,
      submitted: !opts.requireSubmit,
      liveSeen: false,
      resolve: resolveFn,
      onSubmit: opts.onSubmit,
    });
    return {
      done,
      cancel: () => {
        watches.delete(id);
      },
    };
  }

  function onEvent(event: AgentEvent): void {
    for (const [id, entry] of watches) {
      if (entry.terminalId !== event.terminalId) continue;
      if (event.event === 'UserPromptSubmit') {
        if (!entry.submitted) entry.onSubmit?.();
        entry.submitted = true;
      } else if (event.event === 'Stop') {
        if (entry.submitted) {
          entry.resolve('stop');
          watches.delete(id);
        }
      } else if (event.event === 'SessionEnd') {
        entry.resolve('ended');
        watches.delete(id);
      }
    }
  }

  /** A launch not yet listed among live terminal ids is not `ended`: only a terminal seen live,
   * then absent, resolves `ended`. */
  function onLive(terminalIds: readonly string[]): void {
    const live = new Set(terminalIds);
    for (const [id, entry] of watches) {
      if (live.has(entry.terminalId)) {
        entry.liveSeen = true;
      } else if (entry.liveSeen) {
        entry.resolve('ended');
        watches.delete(id);
      }
    }
  }

  return { watch, onEvent, onLive };
}

/** The one instance every flow shares. */
export const adeTurns = createTurnWatcher();
