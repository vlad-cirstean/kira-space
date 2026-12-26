// The real app on a real repository: imported through its own folder picker, the graph drawn from
// real git. The picker is the desktop portal's, faked on a private bus. Needs Xvfb, openbox,
// dbus-daemon, git and Go.

import { expect, test } from 'bun:test';
import { execFileSync } from 'node:child_process';
import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { type App, committedRepo, textOf, until, useStage } from './desktop';

let app: App;
const stage = useStage(() => app);

const commit = (root: string, file: string, subject: string) => {
  writeFileSync(join(root, file), `${file}\n`);
  const author = ['-c', 'user.name=spec', '-c', 'user.email=spec@example.invalid'];
  execFileSync('git', ['-C', root, 'add', file]);
  execFileSync('git', ['-C', root, ...author, 'commit', '-qm', subject]);
};

test('imports a repository through the folder picker and opens its graph', async () => {
  const portal = await stage().portal();
  app = await stage().launch({ env: portal.env });
  const repo = committedRepo(join(app.home, 'smoke'), 'a.txt', 'a\n');
  commit(repo, 'b.txt', 'second commit');

  portal.pick(repo);
  // The start page leads to the repository list, where the import is.
  await app.clickOn('git-start-import', 0);
  await app.clickOn('ade-repos-import', 0);
  await app.match('ade-repos-repo-head', { text: 'smoke' }, 0);
  expect(portal.asked()).toEqual([expect.objectContaining({ directory: true })]);
  await app.mode('git');
  const row = await app.match('repo-row', { text: 'smoke' }, 0);

  await app.click(row, 0);
  await app.match('connection-state', { text: 'onnected' }, 0);
  const graph = await until(
    'the graph shows the second commit',
    async () => textOf(await app.waitFor('repo-graph-host', 0)),
    (text) => text.includes('second commit'),
  );
  expect(graph).toContain('second commit');
}, 120_000);
