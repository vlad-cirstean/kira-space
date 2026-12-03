import type { ConsoleExplainResult } from '@bindings/models.js';
import type { Plan } from '@bindings-internal/queryplan/models.js';
import { restoreAfterEach } from '@workbench/testing/unit/restoreAfterEach';
import { setActivePinia } from 'pinia';
import { pinia } from '../../../../frontend/src/state/pinia';
import { benignTabsSave } from './benignTabsSave.ts';

/** Shared pinia/bridge/store bootstrap for the console-*.spec.ts run()/stop() race tests (P12
 *  rounds 1-2) — each spec drives ConsoleViewStore end to end against real store wiring. Pass
 *  `control: true` for the specs that also stub the control bridge (opsCancel). */
export async function bootstrapConsole(opts: { control?: boolean } = {}) {
  setActivePinia(pinia);

  const { data } = await import('../../../../frontend/src/studio/bridge/data');
  restoreAfterEach(data);

  // createTabsStore's saveIfChanged serialises every save through one persistent chain (enqueueSave). Every console-*.spec.ts
  // shares ONE tabsStore singleton across the tests/unit run (Pinia + this module's shared `pinia`), and opening a console tab
  // below fires a real, un-mocked control.tabsSave whose generic Call() stub (wailsRuntime.ts) never settles for a call nobody
  // awaits. That would permanently wedge the shared chain and starve every later spec's tabsSave assertions.
  // The benign override is set before restoreAfterEach snapshots control, not in beforeEach: the enqueued save can settle on a
  // tick past this file's afterEach (same hazard as stream-count-honors-filter.spec.ts; only reproduces with ~90+ spec files
  // loaded), so a beforeEach/afterEach-scoped override races the chain back onto the hanging default and wedges it for every
  // later spec in the process. That is worse than the single-file leak restoreAfterEach.ts warns about.
  const controlMod = await import('../../../../frontend/src/studio/bridge/control');
  (controlMod.control as unknown as { tabsSave: () => Promise<void> }).tabsSave = () =>
    Promise.resolve();
  restoreAfterEach(controlMod.control);
  await benignTabsSave();

  let control: typeof import('../../../../frontend/src/studio/bridge/control').control | undefined;
  if (opts.control) {
    control = controlMod.control;
  }

  const { useConnectionsStore } = await import('../../../../frontend/src/studio/state/connections');
  const connectionsStore = useConnectionsStore();
  const { useTabsStore } = await import('../../../../frontend/src/state/tabs');
  const tabsStore = useTabsStore();
  const { useConsoleViewStore } = await import(
    '../../../../frontend/src/studio/views/console/state'
  );
  const consoleViewStore = useConsoleViewStore();

  return { data, control, connectionsStore, tabsStore, consoleViewStore };
}

/** A hand-built Go plan for a Seq Scan estimated at `rows` rows read, flagged from the default
 *  100,000-row threshold. These specs test run-flow races, not parsing (Go's queryplan does that). */
export function scanPlan(rows: number): Plan {
  const over = rows >= 100_000;
  return {
    kind: 'postgres',
    root: {
      label: 'Seq Scan',
      relation: 't',
      estimatedRows: rows,
      metrics: [],
      issues: [],
      children: [],
    },
    estimatedRowsRead: rows,
    issues: over
      ? [{ severity: 'warn', code: 'wide-scan', message: `Seq Scan on t reads ${rows} rows.` }]
      : [],
    overThreshold: over,
  };
}

export function explainResult(...plans: Plan[]): ConsoleExplainResult {
  return { plans, truncated: false };
}
