// The app itself on a private X display with openbox: `kira-testhost --window` runs `kira-app`'s
// start with a real `kira-data` on a scratch home. Protocol:
// `docs/architecture/gpui-testing.md`.
// Held until P1027: every spec over this stage boots through a session window, so no check runs them.

import { afterAll, afterEach, beforeAll } from 'bun:test';
import { type ChildProcess, execFileSync, spawn } from 'node:child_process';
import { chmodSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { basename, dirname, join, resolve } from 'node:path';
import { createInterface } from 'node:readline';
import type { Readable } from 'node:stream';
import { binary, buildCrate } from './cargo';

const REPO = resolve(__dirname, '../../..');
export const sleep = (ms: number) => new Promise<void>((done) => setTimeout(done, ms));

interface Box {
  x: number;
  y: number;
  w: number;
  h: number;
}
export interface Node {
  testid?: string;
  attrs?: Record<string, string>;
  box: Box;
  clip?: Box | null;
  text?: string;
  value?: string;
  label?: string;
  selected?: boolean;
  disabled?: boolean;
  children?: Node[];
}
export interface WindowInfo {
  n: number;
  key: string | null;
  title: string;
  active: boolean;
  minimized: boolean;
  bounds: Box;
}
interface Reply {
  result?: unknown;
  error?: { kind: string; message: string };
  tree?: Node;
  windows?: WindowInfo[];
}

/** Every node under `root` with `testid`, in paint order. */
export const find = (root: Node | undefined, testid: string): Node[] => {
  if (!root) return [];
  const here = root.testid === testid ? [root] : [];
  return here.concat(...(root.children ?? []).map((child) => find(child, testid)));
};
/** All text painted under `node`. */
export const textOf = (node: Node): string =>
  node.text ?? (node.children ?? []).map(textOf).join('');
export const rows = (root: Node | undefined): string[] =>
  find(root, 'terminal-row').map((row) => textOf(row).trimEnd());

export const until = async <T>(
  what: string,
  read: () => Promise<T>,
  ok: (value: T) => boolean,
  ms = 20_000,
): Promise<T> => {
  const end = Date.now() + ms;
  for (;;) {
    const value = await read();
    if (ok(value)) return value;
    if (Date.now() > end) throw new Error(`timeout: ${what}\n${JSON.stringify(value, null, 1)}`);
    await sleep(50);
  }
};

/** A new git repository at `root` with `text` committed as `file`. */
export const committedRepo = (root: string, file: string, text: string): string => {
  mkdirSync(root);
  writeFileSync(join(root, file), text);
  const author = ['-c', 'user.name=spec', '-c', 'user.email=spec@example.invalid'];
  for (const args of [
    ['init', '-q'],
    ['add', file],
    [...author, 'commit', '-qm', 'a'],
  ]) {
    execFileSync('git', ['-C', root, ...args]);
  }
  return root;
};

/** A Go program of the repo that answers one JSON line per event and ends with its stdin. */
export interface Program {
  /** The lines printed so far, the first one its "ready". */
  lines: Record<string, unknown>[];
  stop(): Promise<void>;
}

export interface LaunchOptions {
  /** The bash script each terminal runs; what runs through `-l -i -c` is run as given. */
  shell?: string;
  /** Variables on top of the app's own. */
  env?: Record<string, string>;
  /** The home of an app that ran before: the same app started again. */
  home?: string;
}

/** Since the last call: the main thread's longest absence and most CPU in one, replies apart. */
type Stats = { rssKb: number; maxGapMs: number; maxBusyMs: number; softwareGpu: boolean };

/** One X server with a window manager and one built backend, shared by the tests of a file. */
export class Stage {
  private constructor(
    readonly dir: string,
    readonly display: string,
    readonly backend: string,
    private readonly processes: ChildProcess[],
  ) {}

  static async start(): Promise<Stage> {
    const dir = mkdtempSync(join(tmpdir(), 'kira-desktop-'));
    const backend = join(dir, 'kira-data');
    execFileSync(
      'go',
      ['build', '-tags', 'server', '-o', backend, './apps/kira-space/cmd/kira-data/'],
      { cwd: REPO, stdio: ['ignore', 'ignore', 'inherit'] },
    );
    buildCrate('kira-testhost', process.env);
    const server = spawn('Xvfb', ['-displayfd', '3', '-screen', '0', '2560x1600x24'], {
      stdio: ['ignore', 'ignore', 'ignore', 'pipe'],
    });
    const number = await new Promise<string>((done, fail) => {
      server.stdio[3]?.once('data', (chunk) => done(String(chunk).trim()));
      server.once('error', fail);
      server.once('exit', () => fail(new Error('Xvfb exited')));
    });
    const display = `:${number}`;
    const manager = spawn('openbox', ['--sm-disable'], {
      stdio: 'ignore',
      env: { ...process.env, DISPLAY: display, HOME: dir },
    });
    await new Promise<void>((done, fail) => {
      manager.once('spawn', done);
      manager.once('error', fail);
    });
    await sleep(500);
    return new Stage(dir, display, backend, [manager, server]);
  }

  stop(): void {
    for (const child of this.processes) child.kill();
    rmSync(this.dir, { recursive: true, force: true });
  }

  /** Builds `pkg`, runs it and waits for its first line. */
  async program(pkg: string, args: string[], env: Record<string, string> = {}): Promise<Program> {
    const bin = join(this.dir, basename(pkg));
    execFileSync('go', ['build', '-o', bin, pkg], {
      cwd: REPO,
      stdio: ['ignore', 'ignore', 'inherit'],
    });
    const proc = spawn(bin, args, {
      stdio: ['pipe', 'pipe', 'inherit'],
      env: { ...process.env, ...env },
    });
    this.processes.push(proc);
    const ended = new Promise<void>((done) => proc.once('exit', () => done()));
    const lines: Record<string, unknown>[] = [];
    await new Promise<void>((done, fail) => {
      proc.once('exit', (code) => fail(new Error(`${pkg} exited ${code} before it was ready`)));
      createInterface({ input: proc.stdout as Readable }).on('line', (line) => {
        lines.push(JSON.parse(line));
        done();
      });
    });
    return {
      lines,
      // Closing stdin is how a program that holds a container ends it.
      stop: async () => {
        proc.stdin?.end();
        const timer = setTimeout(() => proc.kill('SIGKILL'), 60_000);
        await ended;
        clearTimeout(timer);
      },
    };
  }

  /**
   * A private session bus with a file chooser portal on it: the app's own picker, where no desktop
   * runs. `pick` sets what the next dialogs answer.
   */
  async portal(): Promise<{
    env: Record<string, string>;
    asked: () => Record<string, unknown>[];
    pick: (path: string) => void;
  }> {
    const bus = spawn('dbus-daemon', ['--session', '--nofork', '--print-address=1'], {
      stdio: ['ignore', 'pipe', 'inherit'],
    });
    this.processes.push(bus);
    const address = await new Promise<string>((done, fail) => {
      bus.stdout?.once('data', (chunk) => done(String(chunk).trim()));
      bus.once('error', fail);
      bus.once('exit', () => fail(new Error('dbus-daemon exited')));
    });
    const env = { DBUS_SESSION_BUS_ADDRESS: address };
    const answer = join(this.dir, 'portal-answer');
    const program = await this.program(
      './internal/flowtest/fakeportal/cmd/fakeportal',
      [answer],
      env,
    );
    return {
      env,
      asked: () => program.lines.slice(1),
      pick: (path) => writeFileSync(answer, path),
    };
  }

  /** The app on a new home, or on `home`. */
  async launch(options: LaunchOptions = {}): Promise<App> {
    const home = options.home ?? mkdtempSync(join(this.dir, 'home-'));
    const space = join(home, '.kira-space');
    mkdirSync(space, { recursive: true });
    const shell = join(home, 'shell.sh');
    const guard = 'if [ "$3" = -c ]; then exec /bin/sh -c "$4"; fi';
    writeFileSync(shell, `#!/bin/bash\n${guard}\n${options.shell ?? 'exec cat'}\n`);
    chmodSync(shell, 0o755);
    const app = new App(this, home, {
      PATH: process.env.PATH ?? '/usr/bin:/bin',
      HOME: home,
      KIRA_SPACE_HOME: space,
      KIRA_INSECURE_SECRETS: '1',
      SHELL: shell,
      LANG: 'C.UTF-8',
      TZ: 'UTC',
      DISPLAY: this.display,
      VK_ICD_FILENAMES: '/usr/share/vulkan/icd.d/lvp_icd.json',
      GPUI_X11_SCALE_FACTOR: '1',
      // HOME is new for each test, so Mesa's default cache would start cold and the app would stall
      // on shader compiles.
      MESA_SHADER_CACHE_DIR: join(dirname(binary('kira-testhost')), 'kira-spec-shaders'),
      GIT_CONFIG_GLOBAL: join(home, '.gitconfig'),
      GIT_CONFIG_NOSYSTEM: '1',
      ...options.env,
    });
    try {
      await until(
        'the first window',
        () => app.look(),
        // A home the app ran in before brings every window it had.
        () => app.windows.length >= 1 && find(app.tree, 'workbench-shell').length > 0,
        40_000,
      );
    } catch (error) {
      // The caller never gets the app, so nothing else would end it.
      await app.close().catch(() => {});
      throw error;
    }
    return app;
  }
}

export class App {
  private readonly proc: ChildProcess;
  private readonly waiting: Array<(line: string) => void> = [];
  private id = 0;
  /** The tree and windows of the last reply. */
  tree: Node | undefined;
  windows: WindowInfo[] = [];
  /** The exit code, once the app ended. */
  readonly ended: Promise<number>;

  constructor(
    stage: Stage,
    readonly home: string,
    env: Record<string, string>,
  ) {
    this.proc = spawn(binary('kira-testhost'), ['--window', '--backend', stage.backend], {
      stdio: ['pipe', 'pipe', 'inherit'],
      env,
    });
    this.ended = new Promise((done) => this.proc.once('exit', (code) => done(code ?? -1)));
    if (!this.proc.stdout) throw new Error('no stdout');
    createInterface({ input: this.proc.stdout }).on('line', (line) => this.waiting.shift()?.(line));
  }

  get pid(): number {
    return this.proc.pid ?? 0;
  }

  async send(cmd: string, fields: Record<string, unknown> = {}): Promise<unknown> {
    let onExit = () => {};
    const line = new Promise<string>((done, fail) => {
      onExit = () => fail(new Error(`the app exited during ${cmd}`));
      this.proc.once('exit', onExit);
      this.waiting.push(done);
    });
    this.id += 1;
    this.proc.stdin?.write(`${JSON.stringify({ id: this.id, cmd, ...fields })}\n`);
    const reply = JSON.parse(await line) as Reply;
    this.proc.removeListener('exit', onExit);
    if (reply.error) throw new Error(`${cmd}: ${reply.error.message}`);
    this.tree = reply.tree;
    this.windows = reply.windows ?? [];
    return reply.result;
  }

  /** The tree of window `n`, or of the active one. */
  async look(n?: number): Promise<Node | undefined> {
    await this.send('read', { window: n });
    return this.tree;
  }

  async waitFor(testid: string, n?: number): Promise<Node> {
    const found = await until(
      `${testid} in window ${n ?? 'active'}`,
      async () => find(await this.look(n), testid),
      (nodes) => nodes.length > 0,
    );
    return found[0] as Node;
  }

  async shows(text: string, n?: number): Promise<string[]> {
    return until(
      `"${text}" in the terminal of window ${n ?? 'active'}`,
      async () => rows(await this.look(n)),
      (lines) => lines.some((line) => line.includes(text)),
    );
  }

  async mouse(
    type: 'move' | 'down' | 'up',
    x: number,
    y: number,
    n?: number,
    modifiers: string[] = [],
  ): Promise<void> {
    await this.send('mouse', { type, x, y, modifiers, window: n });
  }

  async click(node: Node, n?: number, button: 'left' | 'right' = 'left'): Promise<void> {
    const box = node.clip ?? node.box;
    await this.raise(n);
    const at = { x: box.x + box.w / 2, y: box.y + box.h / 2, button, window: n };
    await this.send('mouse', { type: 'down', ...at });
    await this.send('mouse', { type: 'up', ...at });
  }

  /** Puts window `n` on top: the pointer reaches whatever window is uppermost at its point. */
  async raise(n?: number): Promise<void> {
    if (n !== undefined && this.windows.length > 1)
      await this.send('text', { text: '', window: n });
  }

  /** The two clicks come inside the system's double-click time. */
  async doubleClick(node: Node, n?: number): Promise<void> {
    await this.click(node, n);
    await this.click(node, n);
  }

  /** The first node of `testid` whose attributes (`data-…`) and text match, once there is one. */
  async match(
    testid: string,
    wanted: { attrs?: Record<string, string>; text?: string } = {},
    n?: number,
  ): Promise<Node> {
    const fits = (node: Node) =>
      Object.entries(wanted.attrs ?? {}).every(([k, v]) => node.attrs?.[`data-${k}`] === v) &&
      (wanted.text === undefined || textOf(node).includes(wanted.text));
    const found = await until(
      `${testid} ${JSON.stringify(wanted)} in window ${n ?? 'active'}`,
      async () => find(await this.look(n), testid).filter(fits),
      (nodes) => nodes.length > 0,
    );
    return found[0] as Node;
  }

  /** Waits until no node has `testid`. */
  async gone(testid: string, n?: number): Promise<void> {
    await until(
      `no ${testid} in window ${n ?? 'active'}`,
      async () => find(await this.look(n), testid),
      (nodes) => nodes.length === 0,
    );
  }

  /** A backend call, as the app's own client makes it; no `args` for a method that takes none. */
  async call(method: string, args?: unknown): Promise<unknown> {
    const answer = (await this.send('call', {
      method,
      args: args === undefined ? [] : [args],
    })) as {
      ok?: unknown;
      failed?: string;
    };
    if (answer.failed !== undefined) throw new Error(`${method}: ${answer.failed}`);
    return answer.ok;
  }

  /** Opens a module from the switcher of window `n`. */
  async mode(name: string, n = 0): Promise<void> {
    const modes = await this.waitFor('mode-switcher', n);
    const tab = modes.children?.find((child) => child.attrs?.['data-mode'] === name);
    if (!tab) throw new Error(`no module ${name}`);
    await this.click(tab, n);
  }

  async clickOn(testid: string, n?: number): Promise<void> {
    await this.click(await this.waitFor(testid, n), n);
  }

  async key(key: string, n?: number): Promise<void> {
    await this.send('key', { key, window: n });
  }

  async type(text: string, n?: number): Promise<void> {
    await this.send('text', { text, window: n });
  }

  async line(text: string, n?: number): Promise<void> {
    await this.type(text, n);
    await this.key('enter', n);
  }

  /**
   * A terminal in the first window, in the module whose "+" opens a shell with no repository,
   * once its screen holds `ready`; it has the keyboard.
   */
  async openTerminal(ready: string): Promise<void> {
    await this.mode('automations');
    await this.clickOn('tab-strip-new', 0);
    await this.shows(ready, 0);
    await this.clickOn('terminal-screen', 0);
  }

  /** The processes below the app: the backend and what it started. */
  children(pid: number = this.pid): number[] {
    let out = '';
    try {
      out = execFileSync('pgrep', ['-P', String(pid)], { encoding: 'utf8' });
    } catch {
      return [];
    }
    return out.split('\n').filter(Boolean).map(Number);
  }

  async stats(): Promise<Stats> {
    return (await this.send('stats')) as Stats;
  }

  /** Quits as the user does, so what was open is written down for the next start. */
  async quit(): Promise<void> {
    // The app may be gone before it answers.
    await this.key('secondary-q', 0).catch(() => {});
    const code = await this.ended;
    if (code !== 0) throw new Error(`the app ended with ${code}`);
  }

  /** Ends the app and its backend; fails when the app had to be killed. */
  async close(): Promise<void> {
    this.proc.stdin?.end();
    let hung = false;
    const timer = setTimeout(() => {
      hung = true;
      this.proc.kill('SIGKILL');
    }, 10_000);
    await this.ended;
    clearTimeout(timer);
    if (hung) throw new Error('the app did not end within 10 s');
  }
}

/** One stage for a spec file; the app a test leaves open is closed after it. */
export const useStage = (app: () => App | undefined): (() => Stage) => {
  let stage: Stage;
  beforeAll(async () => {
    stage = await Stage.start();
  }, 600_000);
  afterEach(async () => {
    await app()?.close();
  });
  afterAll(() => stage.stop());
  return () => stage;
};
