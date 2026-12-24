import type { UiPage } from '@workbench/testing/ui/driver/api';
import { serveService } from '@workbench/testing/ui/mockRuntime';

export interface DockerMockError {
  error: { code: string; message: string; details?: unknown };
}

/** Answers one bound `DockerService` method: the value to return, or `{ error }` to fail it. */
export type DockerHandler = (args: unknown) => unknown | DockerMockError | Promise<unknown>;

export interface InstallDockerMocksOptions {
  /** The app's bridge package path, as in its own `tests/ui/support/mockRuntime.ts`. */
  bridgePkg: string;
  handlers: Readonly<Record<string, DockerHandler>>;
}

export interface DockerMockHandle {
  /** Every `DockerService` call answered, in order. */
  calls(method?: string): Array<{ method: string; args: unknown }>;
}

const FIRE_AND_FORGET = [
  'Watch',
  'Unwatch',
  'StatsSubscribe',
  'StatsUnsubscribe',
  'LogsOpen',
  'LogsClose',
  'ExecWrite',
  'ExecResize',
  'ExecClose',
];

const isMockError = (v: unknown): v is DockerMockError =>
  typeof v === 'object' && v !== null && 'error' in v;

/** Serves the `DockerService.*` calls on either driver; call after `relaunch()`. */
export async function installDockerMocks(
  page: UiPage,
  options: InstallDockerMocksOptions,
): Promise<DockerMockHandle> {
  const prefix = `${options.bridgePkg}.DockerService.`;
  const log: Array<{ method: string; args: unknown }> = [];

  await serveService(page, prefix, async (method, args) => {
    log.push({ method, args });
    const handler = options.handlers[method];
    if (!handler) {
      if (FIRE_AND_FORGET.includes(method) || method === 'Contexts') {
        return { kind: 'value', json: method === 'Contexts' ? '[]' : 'null' };
      }
      const message = `no docker mock handler for ${method}`;
      return { kind: 'error', error: { code: 'E_FIXTURE_MISS', message } };
    }
    const result = await handler(args);
    if (isMockError(result)) return { kind: 'error', error: result.error };
    return { kind: 'value', json: result === undefined ? 'null' : JSON.stringify(result) };
  });

  return {
    calls: (method) => (method ? log.filter((c) => c.method === method) : log),
  };
}
