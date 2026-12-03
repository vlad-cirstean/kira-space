import type {
  AgentActivity,
  AgentEvent,
  AgentSession,
  AgentSessionsEvent,
} from '@shared/domain/agent';
import { defineStore } from 'pinia';
import { reactive, toRefs } from 'vue';
import { reduceAgentActivity } from './agentActivity';
import { hydrateThenSubscribe } from './hydrateThenSubscribe';

// Control seam a host implements over its terminal/agent-hooks surface; names match
// bridge/control.ts so a control object typechecks structurally.
export interface AgentSessionsControl {
  terminalAgentSessions(): Promise<AgentSessionsEvent>;
  onAgentSessions(cb: (event: AgentSessionsEvent) => void): () => void;
  onAgentEvent(cb: (event: AgentEvent) => void): () => void;
}

// Running-agent-sessions store, pushed from Go like state/cacheStats.ts: Go is the only writer, so
// nothing needs arbitrating. No `extend` seam.
export function createAgentSessionsStore(control: AgentSessionsControl) {
  return defineStore('agentSessions', () => {
    const state = reactive({
      sessions: [] as AgentSession[],
      // Keyed by terminalId. The reducer is the only writer that adds an entry; applySessions only
      // prunes, so a killed tab's activity disappears even when SessionEnd never arrived.
      activity: new Map<string, AgentActivity>(),
    });

    // Replaces the list wholesale and prunes activity of unlisted terminal ids.
    function applySessions(event: AgentSessionsEvent): void {
      state.sessions = event.sessions;
      const live = new Set(event.sessions.map((s) => s.terminalId));
      for (const terminalId of state.activity.keys()) {
        if (!live.has(terminalId)) state.activity.delete(terminalId);
      }
    }

    function agentActivityFor(terminalId: string): AgentActivity | undefined {
      return state.activity.get(terminalId);
    }

    // SessionEnd drops the entry here: AgentActivity's shape cannot express "no entry".
    function applyEvent(event: AgentEvent): void {
      if (event.event === 'SessionEnd') {
        state.activity.delete(event.terminalId);
        return;
      }
      state.activity.set(
        event.terminalId,
        reduceAgentActivity(state.activity.get(event.terminalId), event, Date.now()),
      );
    }

    let unsubscribeSessions: (() => void) | null = null;
    let unsubscribeEvent: (() => void) | null = null;

    // Boot hydrate: a window opened after sessions started needs a snapshot (the channel fires on
    // change only). Activity is runtime-only, so none shows until the next hook.
    async function initAgentSessions(): Promise<void> {
      unsubscribeSessions?.();
      unsubscribeEvent?.();
      unsubscribeSessions = null;
      unsubscribeEvent = null;
      unsubscribeSessions = await hydrateThenSubscribe({
        snapshot: () => control.terminalAgentSessions(),
        subscribe: (cb) => control.onAgentSessions(cb),
        apply: applySessions,
      });
      unsubscribeEvent = control.onAgentEvent(applyEvent);
    }

    return { ...toRefs(state), agentActivityFor, initAgentSessions };
  });
}
