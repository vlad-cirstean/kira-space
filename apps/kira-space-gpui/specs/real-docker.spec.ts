// The Docker module of the real app against the real engine: a compose-labelled container listed,
// its logs, an exec session and stop. Skipped without an engine, and failing under
// KIRA_FLOW_DOCKER=require. Needs Xvfb, openbox and Go.

import { expect, test } from 'bun:test';
import { execFileSync } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import { type App, find, rows, until, useStage } from './desktop';

// bash image: busybox ash can swallow an Enter that follows its cursor-position query.
const IMAGE = 'mirror.gcr.io/library/bash:5.2';

let app: App;
const stage = useStage(() => app);

const docker = (...args: string[]): string =>
  execFileSync('docker', args, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] }).trim();

/** The engine's address, which the app's own home would not find in a docker context. */
const engine = (): string | undefined => {
  try {
    docker('version', '--format', '{{.Server.Version}}');
  } catch {
    if (process.env.KIRA_FLOW_DOCKER === 'require') throw new Error('docker: no engine');
    return undefined;
  }
  return (
    process.env.DOCKER_HOST ||
    docker('context', 'inspect', '--format', '{{.Endpoints.docker.Host}}')
  );
};
const host = engine();

test.skipIf(!host)(
  'lists a compose-labelled container, shows its logs, execs into it and stops it',
  async () => {
    const id = randomUUID().slice(0, 8);
    const project = `kiraflow-app-${id}`;
    const name = `kira-flow-app-${id}-web`;
    const labels = [
      `kira.flowtest=app-${id}`,
      `com.docker.compose.project=${project}`,
      'com.docker.compose.service=web',
    ].flatMap((label) => ['--label', label]);
    docker(
      'run',
      '-d',
      '--name',
      name,
      '--stop-timeout',
      '1',
      ...labels,
      IMAGE,
      'sh',
      '-c',
      'echo kira-ready; exec sleep 300',
    );
    try {
      app = await stage().launch({ env: { DOCKER_HOST: host as string } });
      await app.mode('docker');
      await app.match('docker-group', { text: project }, 0);
      const row = (state: string) =>
        app.match('docker-row', { attrs: { name, 'container-state': state } }, 0);
      await app.click(await row('running'), 0);
      await app.waitFor('docker-container-detail', 0);

      await app.clickOn('docker-tab-logs', 0);
      await app.match('docker-log-line', { text: 'kira-ready' }, 0);

      await app.clickOn('docker-tab-terminal', 0);
      await app.clickOn('docker-exec-new', 0);
      await app.clickOn('terminal-screen', 0);
      const screen = async () => rows(await app.look(0));
      const shows = (text: string) =>
        until(`"${text}" in the exec session`, screen, (lines) =>
          lines.some((line) => line.includes(text)),
        );
      await app.type('echo kira-$((1+1))', 0);
      await shows('echo kira-$((1+1))');
      await app.key('enter', 0);
      await shows('kira-2');

      // Stop shows on the row under the pointer.
      const running = await row('running');
      await app.mouse(
        'move',
        running.box.x + running.box.w / 2,
        running.box.y + running.box.h / 2,
        0,
      );
      const stop = await until(
        'the stop button',
        async () => find(await row('running'), 'docker-row-stop'),
        (found) => found.length > 0,
      );
      await app.click(stop[0] as (typeof stop)[number], 0);
      expect((await row('exited')).attrs?.['data-container-state']).toBe('exited');
      expect(docker('inspect', '--format', '{{.State.Running}}', name)).toBe('false');
    } finally {
      docker('rm', '-f', '-v', name);
    }
  },
  180_000,
);
