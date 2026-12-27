import type { UiPage } from '@workbench/testing/ui/driver/api';
import type { createContract } from '../contract';
import type { UiFixturesOptions } from '../fixtures';
import type { ControlMockHandle, ControlSnapshot } from '../mockRuntime';

// What a shared scenario needs from an app: its `test`, IPC channel map and contract loader.
export interface ScenarioFixtures {
  relaunch: (
    options?: UiFixturesOptions & { control?: readonly ControlSnapshot[] },
  ) => Promise<{ window: UiPage; control: ControlMockHandle }>;
}

export type ScenarioTest = (
  title: string,
  body: (fixtures: ScenarioFixtures) => Promise<void>,
) => void;

export interface ScenarioEnv<K extends string> {
  test: ScenarioTest;
  ipc: Record<K, string>;
  contract: ReturnType<typeof createContract>;
}
