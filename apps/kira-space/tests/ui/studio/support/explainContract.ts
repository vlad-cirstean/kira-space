import type { ControlSnapshot } from '../../../ipc/support/types';
import { contract } from '../../support/contract';
import { IPC } from '../../support/ipcChannels';

// ConsoleService.Explain's answers, as the Go flow test (dbflow console_explain_test.go) stores them
// in tests/contract/studio-console-explain.json. The UI specs replay the same scenario: the mock
// answers consoleExplain from the contract, so the renderer is checked against what Go returns.

export interface ContractPlanNode {
  label: string;
  detail?: string;
}

export interface ContractPlan {
  kind: string;
  root: ContractPlanNode;
  issues: Array<{ severity: string; code: string; message: string }>;
  estimatedRowsRead?: number | null;
  overThreshold: boolean;
  raw?: string;
}

export interface ContractExplain {
  plans: ContractPlan[];
  truncated: boolean;
}

const SCENARIO = 'studio-console-explain';

export type ExplainKey = 'pg#flagged' | 'pg#unflagged' | 'sqlite#scan' | 'truncated';

export const explainContract = (key: ExplainKey): ContractExplain =>
  contract<ContractExplain>(SCENARIO, key);

export const explainSnap = (key: ExplainKey): ControlSnapshot => ({
  channel: IPC.consoleExplain,
  response: explainContract(key),
});

export const explainFailureSnap = (message: string): ControlSnapshot => ({
  channel: IPC.consoleExplain,
  error: { code: 'E_QUERY', message },
});

const SKIP_KEYS = new Set(['raw', 'kind', 'code', 'severity', 'unit']);

function collectStrings(value: unknown, out: Set<string>): void {
  if (typeof value === 'string') out.add(value);
  else if (Array.isArray(value)) for (const v of value) collectStrings(v, out);
  else if (value && typeof value === 'object') {
    for (const [k, v] of Object.entries(value)) {
      if (SKIP_KEYS.has(k)) continue;
      // The view renders a node's metrics as one joined line.
      if (k === 'metrics' && Array.isArray(v) && v.length > 0) {
        out.add(
          v.map((m: { label: string; value: string }) => `${m.label}: ${m.value}`).join(' · '),
        );
      }
      collectStrings(v, out);
    }
  }
}

/** Every string Go put in the contract plan that the view renders as text: node labels, relations,
 *  details, issue messages, metric labels and values. Backend English, not catalog text. */
export function planBackendTexts(key: ExplainKey = 'pg#flagged'): string[] {
  const out = new Set<string>();
  collectStrings(explainContract(key).plans, out);
  return [...out];
}

const escapeRe = (text: string): string => text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');

/** A regex matching exactly one of `texts`. */
export const exactly = (texts: string[]): RegExp =>
  new RegExp(`^(${texts.map(escapeRe).join('|')})$`);

interface LoggedCall {
  channel: string;
  args: unknown;
}

/** The args the renderer sent to ConsoleService.Explain, in call order. */
export const explainCalls = (
  log: LoggedCall[],
): Array<{ statements: string[]; thresholdRows: number; connectionId: string; opId: string }> =>
  log
    .filter((e) => e.channel === IPC.consoleExplain)
    .map(
      (e) =>
        e.args as {
          statements: string[];
          thresholdRows: number;
          connectionId: string;
          opId: string;
        },
    );
