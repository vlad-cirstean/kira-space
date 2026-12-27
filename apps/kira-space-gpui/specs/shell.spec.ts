// The shell of the real app on a private X display with openbox: windows, tabs torn between them,
// closing, quitting and a backend that dies. Needs Xvfb, openbox and Go.

import { Database } from 'bun:sqlite';
import { expect, test } from 'bun:test';
import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import {
  type App,
  committedRepo,
  find,
  type Node,
  rows,
  sleep,
  textOf,
  until,
  useStage,
} from './desktop';

let app: App;
const stage = useStage(() => app);

const COUNTER = 'echo READY\ni=0\nwhile :; do i=$((i+1)); echo "n=$i"; sleep 0.2; done';
const ECHO = 'echo READY\nexec cat';

const window = (n: number) => app.windows.find((open) => open.n === n);
const keys = () => app.windows.map((open) => open.key ?? '');
const windows = async (count: number) => {
  await until(
    `${count} windows`,
    async () => {
      await app.look();
      return app.windows.length;
    },
    (have) => have === count,
  );
};
const gone = (pid: number): boolean => {
  try {
    process.kill(pid, 0);
    return false;
  } catch {
    return true;
  }
};
const descendants = (pid: number): number[] =>
  app.children(pid).flatMap((child) => [child, ...descendants(child)]);
const call = (method: string, args: Record<string, unknown>) => app.call(method, args);

const counted = (lines: string[]): number[] =>
  lines.flatMap((line) => (line.startsWith('n=') ? [Number(line.slice(2))] : []));
/** The numbers on screen follow one another: no line lost or doubled. */
const expectUnbroken = (numbers: number[]) => {
  expect(numbers.length).toBeGreaterThan(5);
  expect(numbers).toEqual(numbers.map((_, i) => (numbers[0] as number) + i));
};
const history = (n: number) =>
  until(
    'a screenful of numbers',
    async () => counted(rows(await app.look(n))),
    (numbers) => numbers.length > 10,
  );
const newest = (n: number) => async () => counted(rows(await app.look(n))).at(-1) ?? 0;

const drag = async (from: [number, number], to: [number, number], n: number) => {
  await app.mouse('down', from[0], from[1], n);
  for (const step of [0.1, 0.4, 0.7, 1]) {
    await app.mouse(
      'move',
      from[0] + (to[0] - from[0]) * step,
      from[1] + (to[1] - from[1]) * step,
      n,
    );
  }
  await app.mouse('up', to[0], to[1], n);
};
const centre = (node: Node): [number, number] => [
  node.box.x + node.box.w / 2,
  node.box.y + node.box.h / 2,
];

/** An opened-files window on a new file holding `hello`, with `x` typed into it and unsaved. */
const unsavedFile = async (): Promise<{ n: number; path: string }> => {
  const path = join(app.home, 'note.md');
  writeFileSync(path, 'hello\n');
  await call('OpenedFilesService.TerminalOpen', {
    terminalId: 'none',
    fallbackCwd: app.home,
    path: 'note.md',
    line: 0,
    col: 0,
  });
  await windows(2);
  const n = app.windows.find((open) => open.key?.startsWith('files-'))?.n as number;
  await app.clickOn('editor-lines', n);
  await app.type('x', n);
  await until(
    'the tab is unsaved',
    async () => find(await app.look(n), 'tab')[0]?.attrs?.['data-dirty'],
    (dirty) => dirty === 'true',
  );
  return { n, path };
};
const editorText = async (n: number) =>
  find(await app.look(n), 'editor-host')[0]?.attrs?.['data-kira-editor-text'];

test('a torn-off tab keeps its terminal, and comes back to a tab strip', async () => {
  app = await stage().launch({ shell: COUNTER });
  await app.openTerminal('READY');
  await until('output', newest(0), (n) => n > 15);
  // A second tab: a window its last tab leaves is closed.
  await app.clickOn('tab-strip-new', 0);
  const [tab, other] = await until(
    'two tabs',
    async () => find(await app.look(0), 'tab'),
    (tabs) => tabs.length === 2,
  );
  if (!tab || !other) throw new Error('a tab is gone');
  await drag(centre(tab), [900, 900], 0);
  await windows(2);
  const torn = app.windows.find((open) => open.n !== 0)?.n as number;
  const after = await until('the torn window shows it', newest(torn), (n) => n > 0);
  await until('output continues', newest(torn), (n) => n > after + 3);
  expectUnbroken(await history(torn));
  expect(find(await app.look(0), 'tab').map((t) => t.attrs?.['data-tab-id'])).toEqual([
    other.attrs?.['data-tab-id'],
  ]);

  // The drop is decided by the bounds the windows reported.
  const strip = (await app.waitFor('tab-strip', 0)) as Node;
  await app.look(torn);
  const [first, second] = [window(0)?.bounds, window(torn)?.bounds];
  if (!first || !second) throw new Error('a window is gone');
  const target: [number, number] = [
    first.x - second.x + strip.box.x + strip.box.w / 2,
    first.y - second.y + strip.box.y + strip.box.h / 2,
  ];
  await drag(centre(await app.waitFor('tab', torn)), target, torn);
  await windows(1);
  const back = await until('back in the first window', newest(0), (n) => n > 0);
  await until('output still continues', newest(0), (n) => n > back + 3);
  expectUnbroken(await history(0));
  expect(find(await app.look(0), 'tab')).toHaveLength(2);
}, 120_000);

test('closing with an unsaved edit asks: cancel keeps the window, discard closes it', async () => {
  app = await stage().launch();
  const { n, path } = await unsavedFile();
  await app.send('closewindow', { window: n });
  // The discard dialog has no Cancel button: its close button cancels.
  await app.clickOn('confirm-dialog-close', n);
  await until(
    'the dialog goes',
    async () => find(await app.look(n), 'confirm-dialog'),
    (dialogs) => dialogs.length === 0,
  );
  expect(window(n)).toBeDefined();
  expect(await editorText(n)).toBe('hello\nx');

  await app.send('closewindow', { window: n });
  await app.clickOn('confirm-dialog-confirm', n);
  await windows(1);
  expect(readFileSync(path, 'utf8')).toBe('hello\n');
}, 120_000);

test('closing the last window keeps the app, and reopening raises it', async () => {
  app = await stage().launch({ shell: COUNTER });
  await app.openTerminal('READY');
  const before = await until('output', newest(0), (n) => n > 3);
  await app.send('closewindow', { window: 0 });
  await until(
    'the window hides',
    async () => {
      await app.look(0);
      return window(0)?.minimized;
    },
    (minimized) => minimized === true,
  );
  expect(app.windows).toHaveLength(1);
  await sleep(1000);
  expect(await app.send('reopen')).toEqual({ raised: true });
  await until(
    'the window is raised',
    async () => {
      await app.look(0);
      return window(0);
    },
    (open) => open?.active === true && !open.minimized,
  );
  await until('its terminal ran on', newest(0), (n) => n > before + 5);
  expectUnbroken(await history(0));
}, 120_000);

test('the quit key asks while an agent runs: cancel stays, accept ends both', async () => {
  app = await stage().launch({ shell: ECHO });
  await app.waitFor('workbench-shell', 0);
  await call('TerminalService.Open', {
    terminalId: 'agent-1',
    windowKey: window(0)?.key,
    cols: 80,
    rows: 24,
    launchKind: 'agent',
    cwd: app.home,
    // The app appends the agent's own flags: the shell reads them as a comment.
    command: 'exec sleep 600 #',
  });
  const [backend] = app.children();
  if (backend === undefined) throw new Error('no backend');
  const agents = await until(
    'the agent runs',
    async () => descendants(backend),
    (pids) => pids.length > 0,
  );

  await app.key('secondary-q', 0);
  await app.clickOn('confirm-dialog-cancel', 0);
  await until(
    'the dialog goes',
    async () => find(await app.look(0), 'confirm-dialog'),
    (dialogs) => dialogs.length === 0,
  );
  expect(agents.map(gone)).toEqual(agents.map(() => false));

  await app.key('secondary-q', 0);
  const confirm = await app.waitFor('confirm-dialog-confirm', 0);
  await app.click(confirm, 0).catch(() => {});
  expect(await app.ended).toBe(0);
  await until(
    'the backend and the agent end',
    async () => [backend, ...agents].filter((pid) => !gone(pid)),
    (left) => left.length === 0,
  );
}, 120_000);

test('popup, proof and files windows open with their size and close', async () => {
  app = await stage().launch();
  await app.waitFor('workbench-shell', 0);
  const size = (prefix: string) => {
    const open = app.windows.find((window) => window.key?.startsWith(prefix));
    return open && { n: open.n, w: open.bounds.w, h: open.bounds.h };
  };
  const opened = async (prefix: string) => {
    const found = await until(
      `a ${prefix} window`,
      async () => {
        await app.look();
        return size(prefix);
      },
      (window) => window !== undefined,
    );
    return found as NonNullable<typeof found>;
  };
  const close = async (n: number) => {
    await app.send('closewindow', { window: n });
    await until(
      'it closes',
      async () => {
        await app.look(0);
        return keys();
      },
      (left) => left.length === 1,
    );
  };

  await app.send('clipboard', { text: 'captured' });
  await app.key('secondary-shift-k', 0);
  const popup = await opened('capture-');
  expect([popup.w, popup.h]).toEqual([560, 320]);
  await app.waitFor('capture-window', popup.n);
  await close(popup.n);

  const { n } = await (async () => {
    writeFileSync(join(app.home, 'note.md'), 'hello\n');
    await call('OpenedFilesService.TerminalOpen', {
      terminalId: 'none',
      fallbackCwd: app.home,
      path: 'note.md',
      line: 0,
      col: 0,
    });
    return opened('files-');
  })();
  expect(size('files-')).toMatchObject({ w: 1280, h: 800 });
  await close(n);

  // A proof window opens on a session an agent submitted: written here as that leaves it.
  const task = (await call('AdeTaskService.CreateTask', {
    title: 'Proof',
    jira: null,
    hostUrl: '',
    notes: '',
    codeRepoIds: [],
    bases: {},
    day: null,
  })) as { id: string };
  const db = new Database(join(app.home, '.kira-space', 'kira.db'));
  db.run(
    "INSERT INTO proof_sessions (id, state, current_rev, created_at, updated_at, name, name_key) VALUES ('p1', 'open', 1, 1, 1, 'Proof', 'proof')",
  );
  db.run(
    "INSERT INTO proof_revisions (session_id, rev, state, created_at, name) VALUES ('p1', 1, 'current', 1, 'Proof')",
  );
  db.run(
    "INSERT INTO proof_task_links (session_id, task_id, source, linked_at, slug) VALUES ('p1', ?, 'agent', 1, 'proof')",
    [task.id],
  );
  db.close();
  await call('ProofService.OpenWindow', { taskId: task.id, slug: 'proof' });
  const proof = await opened('proof-');
  expect([proof.w, proof.h]).toEqual([1152, 720]);
  expect(textOf((await app.look(proof.n)) as Node)).toContain('Proof');
  await close(proof.n);
}, 120_000);

test('the capture chord fires over another app, follows its setting, and a second holder is told', async () => {
  app = await stage().launch();
  await app.waitFor('workbench-shell', 0);
  const other = await stage().launch();
  try {
    const status = async (of: App) =>
      (await of.call('CaptureService.Status')) as { state: string; reason?: string };
    const popups = async () => {
      await app.look(0);
      return app.windows.filter((open) => open.key?.startsWith('capture-'));
    };
    /** Both chords go through the X server, so its grab decides which app gets them. */
    const pressOver = async (chord: string) => {
      await other.key(chord, 0);
    };
    const fires = async (chord: string) => {
      await pressOver(chord);
      const [popup] = await until('the popup opens', popups, (open) => open.length === 1);
      await sleep(500);
      expect(await popups()).toHaveLength(1);
      await app.send('closewindow', { window: popup?.n });
      await until('the popup closes', popups, (open) => open.length === 0);
    };
    const silent = async (chord: string) => {
      await pressOver(chord);
      await sleep(500);
      expect(await popups()).toHaveLength(0);
    };
    const capture = (of: App, patch: Record<string, unknown>) =>
      of.call('SettingsService.Set', { patch: { capture: patch } });

    expect((await status(app)).state).toBe('active');
    const refused = await status(other);
    expect(refused.state).toBe('failed');
    expect(refused.reason).toBeTruthy();
    expect(await other.look(0)).toBeDefined();

    await app.send('clipboard', { text: 'captured' });
    await fires('secondary-shift-k');

    await capture(app, { hotkey: 'CmdOrCtrl+Shift+J' });
    await until(
      'the new chord holds',
      () => status(app),
      (now) => now.state === 'active',
    );
    await silent('secondary-shift-k');
    await fires('secondary-shift-j');
    // It takes back a chord it released a moment ago: off and on, then away and back.
    const retakes = async (...patches: Record<string, unknown>[]) => {
      for (const patch of patches) await capture(app, patch);
      expect(await status(app)).toMatchObject({ state: 'active' });
    };
    await retakes({ enabled: false }, { enabled: true });
    await retakes({ hotkey: 'CmdOrCtrl+Shift+K' }, { hotkey: 'CmdOrCtrl+Shift+J' });
    await fires('secondary-shift-j');
    // A press of a chord still grabbed but no longer wanted is ignored, so only another holder
    // shows that a chord was released.
    const takes = async (hotkey: string) => {
      await capture(other, { hotkey });
      await until(
        `the other app takes ${hotkey}`,
        () => status(other),
        (now) => now.state === 'active',
      );
    };
    await takes('CmdOrCtrl+Shift+K');

    await capture(app, { enabled: false });
    await until(
      'capture is off',
      () => status(app),
      (now) => now.state === 'off',
    );
    await silent('secondary-shift-j');
    await takes('CmdOrCtrl+Shift+J');
  } finally {
    await other.close();
  }
}, 120_000);

const killBackend = async (): Promise<number> => {
  const [backend] = app.children();
  if (backend === undefined) throw new Error('no backend');
  process.kill(backend, 'SIGKILL');
  return backend;
};
const restarted = (old: number) =>
  until(
    'a new backend',
    async () => app.children().filter((pid) => pid !== old),
    (pids) => pids.length === 1,
  );

/** A call the backend that is up now answers. */
const answers = () =>
  until(
    'a new call works',
    async () =>
      call('OpenedFilesService.TerminalResolve', {
        terminalId: 'none',
        fallbackCwd: app.home,
        paths: ['note.md'],
      }).catch((error: Error) => error.message),
    (answer) => typeof answer === 'object',
  );

test('a killed backend leaves windows and edits, ends the terminal and answers again', async () => {
  app = await stage().launch({ shell: ECHO });
  await app.openTerminal('READY');
  const { n } = await unsavedFile();
  const before = keys();
  await restarted(await killBackend());
  const footer = await app.waitFor('repo-terminal-footer', 0);
  expect(textOf(footer)).toContain('restarted');
  expect(keys()).toEqual(before);
  expect(await editorText(n)).toBe('hello\nx');
  expect(find(app.tree, 'tab')[0]?.attrs?.['data-dirty']).toBe('true');
  await answers();
}, 120_000);

test('a restarted backend keeps unsaved edits of a repository file and is read again', async () => {
  app = await stage().launch();
  await app.waitFor('workbench-shell', 0);
  const root = committedRepo(join(app.home, 'demo-repo'), 'a.ts', 'hello\n');
  await call('CodeWorkspaceService.ImportRepo', { path: root });
  await call('OpenedFilesService.TerminalOpen', {
    terminalId: 'none',
    fallbackCwd: root,
    path: 'a.ts',
    line: 0,
    col: 0,
  });
  await windows(2);
  const n = app.windows.find((open) => open.key?.startsWith('files-'))?.n as number;
  /** The names in the first window's repository list. */
  const listed = async () =>
    find(await app.look(0), 'repo-row')
      .map(textOf)
      .join();
  await until('the repository is listed', listed, (names) => names.includes('demo-repo'));
  await app.clickOn('repo-file-edit', n);
  await app.clickOn('editor-lines', n);
  await app.key('secondary-end', n);
  await app.type('unsaved', n);
  await app.waitFor('repo-file-modified', n);

  // Written behind the backend's back, so no push tells it: only a read after the restart shows it.
  const db = new Database(join(app.home, '.kira-space', 'kira.db'));
  db.run("UPDATE code_repos SET name = 'renamed-repo'");
  db.close();
  await restarted(await killBackend());

  await until('the repository list is read again', listed, (names) =>
    names.includes('renamed-repo'),
  );
  expect(await editorText(n)).toBe('hello\nunsaved');
  expect(find(app.tree, 'repo-file-modified')).toHaveLength(1);
  expect(find(app.tree, 'tab-badge')).toHaveLength(1);
  await answers();
  expect(readFileSync(join(root, 'a.ts'), 'utf8')).toBe('hello\n');
}, 120_000);

test('three backend deaths in a row end in the failure view and exit code 5', async () => {
  app = await stage().launch();
  await app.waitFor('workbench-shell', 0);
  // A backend that answered was up, so its death is a crash and not a start that failed.
  for (let death = 0; death < 2; death++) {
    await restarted(await killBackend());
    await answers();
  }
  await killBackend();
  const quit = await app.waitFor('boot-failure-quit');
  await app.click(quit).catch(() => {});
  expect(await app.ended).toBe(5);
}, 120_000);
