import type { UiPage } from '@workbench/testing/ui/driver/api';
import {
  type CallMatcher,
  type CallMatcherConfig,
  type ControlLogEntry,
  type ControlSnapshot,
  createCallMatcher,
} from './driver/calls.ts';
import { driverOf, registerMatcher, type ServiceAnswer } from './driver/ops.ts';

export type {
  ControlLogEntry,
  ControlSnapshot,
} from './driver/calls.ts';

/** The call and event mock core; the app's `tests/ui/support/mockRuntime.ts` adds the bound-call
 * table, wildcard defaults and two app hooks. */

export interface ControlMockHandle {
  /** Every Call this mock actually answered, in order. */
  log(): ControlLogEntry[];
  /** Releases one call on `channel` held with `hold: true`; safe before the request arrives,
   * since the release is banked. */
  release(channel: string): void;
  /** From now on answers every call on `channel` with `response`, whatever its snapshots say, to
   * change a polled channel mid-test. */
  respond(channel: string, response: unknown): void;
}

/** `FQN_SUFFIX_BY_IPC_KEY`'s pairs of IPC key and legacy channel string with bridge-qualified
 * FQN, both directions. */
export function buildChannelMaps(
  ipc: Readonly<Record<string, string>>,
  fqnSuffixByIpcKey: Readonly<Record<string, string>>,
  bridgePkg: string,
): {
  channelToFqn: Readonly<Record<string, string>>;
  fqnToChannel: Readonly<Record<string, string>>;
} {
  const channelToFqn: Readonly<Record<string, string>> = Object.freeze(
    Object.fromEntries(
      Object.entries(fqnSuffixByIpcKey).map(([key, suffix]) => [
        ipc[key],
        `${bridgePkg}.${suffix}`,
      ]),
    ),
  );
  const fqnToChannel: Readonly<Record<string, string>> = Object.freeze(
    Object.fromEntries(Object.entries(channelToFqn).map(([channel, fqn]) => [fqn, channel])),
  );
  return { channelToFqn, fqnToChannel };
}

export interface InstallControlMocksConfig extends CallMatcherConfig {
  fqnToChannel: Readonly<Record<string, string>>;
  /** Runs for each answer the app received. */
  onAnswered?: Parameters<CallMatcher['onAnswered']>[0];
}

/** Answers the app's control calls from `snapshots`, through the driver of `page`. */
export async function installControlMocks(
  page: UiPage,
  snapshots: readonly ControlSnapshot[],
  config: InstallControlMocksConfig,
): Promise<ControlMockHandle> {
  const matcher = createCallMatcher(snapshots, config);
  if (config.onAnswered) matcher.onAnswered(config.onAnswered);
  registerMatcher(page, matcher);
  driverOf(page).serveCalls(matcher, config.fqnToChannel);

  return {
    log: () => matcher.log(),
    release: matcher.release,
    respond: matcher.respond,
  };
}

/** Answers the bound calls under `prefix` with `answer`. Call after `installControlMocks`: the
 * last one served wins. */
export async function serveService(
  page: UiPage,
  prefix: string,
  answer: ServiceAnswer,
): Promise<void> {
  driverOf(page).serveService(prefix, answer);
}

/** Resolves once a view has subscribed to `name`. */
export const waitForListener = (page: UiPage, name: string): Promise<void> =>
  driverOf(page).listenerReady(name);

/** Delivers a pushed event to the app. */
export const emitEvent = (page: UiPage, name: string, data: unknown): Promise<void> =>
  driverOf(page).emit(name, data);
