import type { UiLocator } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';

// Task agent indicator both surfaces assert: an empty grey circle is no agent open, a check is an
// agent open and none running; input, working and unseen win in that order. The running tip and
// count name the working agents only. The sessions are the
// wire rows; the state is derived in the frontend, so the table is shared by the desktop card and
// the phone row. Backend half for the wire fields: adeflow TestSessionStatusBackgroundAndUnseen.
export interface AgentCase {
  name: string;
  sessions: Record<string, unknown>[];
  state: 'none' | 'open' | 'running' | 'input' | 'unseen';
  glyph: 'circle' | 'check' | 'working' | 'input' | 'unseen';
  /** The tooltip and aria label. */
  tip: string;
  /** Count shown next to the glyph; '' for none. */
  count: string;
}

const OPEN = { state: 'running', activity: 'idle' };
const STOPPED = { state: 'stopped', activity: 'idle' };

export const AGENT_CASES: AgentCase[] = [
  {
    name: 'no sessions',
    sessions: [],
    state: 'none',
    glyph: 'circle',
    tip: 'No agent open',
    count: '',
  },
  {
    name: 'one stopped, seen',
    sessions: [STOPPED],
    state: 'none',
    glyph: 'circle',
    tip: 'No agent open',
    count: '',
  },
  {
    name: 'one open idle',
    sessions: [OPEN],
    state: 'open',
    glyph: 'check',
    tip: 'Agent open, not running',
    count: '',
  },
  {
    name: 'two open idle',
    sessions: [OPEN, OPEN],
    state: 'open',
    glyph: 'check',
    tip: '2 agents open, none running',
    count: '2',
  },
  {
    name: 'one working, one idle',
    sessions: [{ state: 'running', activity: 'working' }, OPEN],
    state: 'running',
    glyph: 'working',
    tip: 'Agent working',
    count: '',
  },
  {
    name: 'two working, one idle',
    sessions: [
      { state: 'running', activity: 'working' },
      { state: 'running', activity: 'working' },
      OPEN,
    ],
    state: 'running',
    glyph: 'working',
    tip: '2 agents working',
    count: '2',
  },
  {
    name: 'input wins over working',
    sessions: [
      { state: 'running', activity: 'input' },
      { state: 'running', activity: 'working' },
    ],
    state: 'input',
    glyph: 'input',
    tip: 'Agent needs your input',
    count: '',
  },
  {
    name: 'stopped, result not viewed',
    sessions: [{ ...STOPPED, unseen: true }],
    state: 'unseen',
    glyph: 'unseen',
    tip: 'Agent finished, result not viewed',
    count: '',
  },
];

/** Wire sessions of one case on a task. Headless, so the wire `activity` drives the state. */
export function sessionsOf(taskId: string, c: AgentCase): Record<string, unknown>[] {
  return c.sessions.map((over, i) => ({
    id: `case${i}`,
    agentSessionId: '',
    provider: 'claude',
    mode: 'headless',
    state: 'running',
    activity: 'idle',
    background: 0,
    unseen: false,
    terminalId: '',
    taskId,
    branchId: '',
    stepId: '',
    runId: '',
    resumes: '',
    cwd: '',
    sandbox: null,
    startedAt: 1_790_060_400_000,
    lastActiveAt: 1_790_067_600_000,
    ...over,
  }));
}

/** Asserts one indicator against its case: state, tooltip, glyph and count. The desktop button
 * names its state `data-sessions`, since its tooltip owns `data-state`. */
export async function expectAgentMark(
  mark: UiLocator,
  c: AgentCase,
  stateAttribute = 'data-sessions',
): Promise<void> {
  await expect(mark, c.name).toHaveAttribute(stateAttribute, c.state);
  await expect(mark, c.name).toHaveAttribute('aria-label', c.tip);
  await expect(mark.locator('[data-glyph]'), c.name).toHaveAttribute('data-glyph', c.glyph);
  const count = mark.locator('[data-testid="task-sessions-count"]');
  if (c.count) await expect(count, c.name).toHaveText(c.count);
  else await expect(count, c.name).toHaveCount(0);
}
