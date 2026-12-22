// Drives a GPUI example through its automation hook (harness/src/hook.rs): every mouse and key
// event reaches the app through the window's own input path. Nothing here calls into the example's
// code. `KIRA_POC_HOST` picks what runs the example:
// - `window` (default): under Xvfb on lavapipe via `scripts/run-headless.sh --serve`;
// - `inprocess`: the view in a test window inside the `testhost` binary;
// - `direct`: the example's own binary on the session's display, for a host without Xvfb.
// Runs on Bun and Node, so `bun test` and Playwright Test both use it.

import { type ChildProcessWithoutNullStreams, execFileSync, spawn } from 'node:child_process';
import { resolve } from 'node:path';

export type Modifier = 'shift' | 'ctrl' | 'alt' | 'cmd';
export type Button = 'left' | 'right';
export type HostKind = 'window' | 'inprocess' | 'direct';

export interface NodeInfo {
  id: string;
  x: number;
  y: number;
  w: number;
  h: number;
  text: string;
  color: string;
  background: string | null;
  fontSize: number;
  selected: boolean;
  attrs: Record<string, string>;
}

const ROOT = resolve(__dirname, '..');
const SCRIPT = `${ROOT}/scripts/run-headless.sh`;
const POLL_MS = 50;
const WAIT_MS = 15_000;

const sleep = (ms: number) => new Promise<void>((done) => setTimeout(done, ms));

const hostKind = (value: string | undefined): HostKind => {
  if (value === undefined || value === '') return 'window';
  if (value === 'window' || value === 'inprocess' || value === 'direct') return value;
  throw new Error(`unknown KIRA_POC_HOST ${value}`);
};

// The command line that serves the hook on stdin and stdout. `window` builds inside its script.
const hostCommand = (
  kind: HostKind,
  example: string,
  args: string[],
  env: NodeJS.ProcessEnv,
): [string, string[]] => {
  if (kind === 'window') return ['sh', [SCRIPT, '--serve', example, '--', ...args]];
  const crate = kind === 'inprocess' ? 'testhost' : example;
  // For a host where the default feature set does not build (macOS without the Metal toolchain).
  const features = env.KIRA_POC_CARGO_FEATURES ? ['--features', env.KIRA_POC_CARGO_FEATURES] : [];
  execFileSync('cargo', ['build', '--locked', '-p', `${crate}@0.0.0`, ...features], {
    cwd: ROOT,
    env,
    stdio: ['ignore', 'ignore', 'inherit'],
  });
  const binary = resolve(ROOT, env.CARGO_TARGET_DIR ?? '/tmp/gpui-target', 'debug', crate);
  return [binary, kind === 'inprocess' ? [example, ...args] : args];
};

interface Pending {
  resolve: (value: unknown) => void;
  reject: (error: Error) => void;
}

/** The running process and its open requests; every window of one example shares it. */
class Host {
  private readonly pending = new Map<number, Pending>();
  private nextId = 1;
  exited = false;
  readonly log: string[] = [];
  private readonly closed: Promise<void>;

  constructor(
    name: string,
    private readonly proc: ChildProcessWithoutNullStreams,
  ) {
    let buffer = '';
    proc.stdout.setEncoding('utf8');
    proc.stdout.on('data', (chunk: string) => {
      buffer += chunk;
      let newline = buffer.indexOf('\n');
      while (newline >= 0) {
        this.line(buffer.slice(0, newline));
        buffer = buffer.slice(newline + 1);
        newline = buffer.indexOf('\n');
      }
    });
    proc.stderr.setEncoding('utf8');
    proc.stderr.on('data', (chunk: string) => {
      for (const l of chunk.split('\n')) if (l) this.log.push(l);
    });
    // A write after the process died fails here; `close` reports it.
    proc.stdin.on('error', () => {});
    this.closed = new Promise((done) => {
      const end = () => {
        this.exited = true;
        for (const p of this.pending.values()) {
          p.reject(new Error(`${name} exited\n${this.log.join('\n')}`));
        }
        this.pending.clear();
        done();
      };
      proc.on('close', end);
      proc.on('error', (error) => {
        this.log.push(error.message);
        end();
      });
    });
  }

  // The example prints `gpu:` and library warnings next to the JSON answers.
  private line(text: string): void {
    if (!text.startsWith('{')) {
      this.log.push(text);
      return;
    }
    const answer = JSON.parse(text) as { id: number | null; result?: unknown; error?: string };
    const pending = answer.id === null ? undefined : this.pending.get(answer.id);
    if (!pending) {
      this.log.push(text);
      return;
    }
    this.pending.delete(answer.id as number);
    if (answer.error !== undefined) pending.reject(new Error(answer.error));
    else pending.resolve(answer.result);
  }

  async waitFor(done: () => boolean, what: string): Promise<void> {
    const end = Date.now() + WAIT_MS * 2;
    while (!done()) {
      if (this.exited) throw new Error(`exited while waiting for ${what}\n${this.log.join('\n')}`);
      if (Date.now() > end) throw new Error(`timeout waiting for ${what}\n${this.log.join('\n')}`);
      await sleep(POLL_MS);
    }
  }

  request(command: Record<string, unknown>): Promise<unknown> {
    if (this.exited) return Promise.reject(new Error(`exited\n${this.log.join('\n')}`));
    const id = this.nextId++;
    return new Promise((done, reject) => {
      this.pending.set(id, { resolve: done, reject });
      this.proc.stdin.write(`${JSON.stringify({ id, ...command })}\n`);
    });
  }

  async close(): Promise<void> {
    if (!this.exited) {
      this.proc.stdin.end();
      await Promise.race([this.closed, sleep(5_000)]);
    }
    if (!this.exited) this.proc.kill();
    await this.closed;
  }
}

export class App {
  private constructor(
    private readonly host: Host,
    private readonly windowIndex: number,
  ) {}

  static async launch(
    example: string,
    args: string[] = [],
    env: Record<string, string> = {},
  ): Promise<App> {
    const merged = { ...process.env, ...env };
    const kind = hostKind(merged.KIRA_POC_HOST);
    const [command, commandArgs] = hostCommand(kind, example, args, merged);
    const proc = spawn(command, commandArgs, { env: { ...merged, KIRA_POC_HOOK: '1' } });
    const host = new Host(example, proc);
    const app = new App(host, 0);
    try {
      if (kind !== 'inprocess') {
        await host.waitFor(() => host.log.some((l) => l.startsWith('gpu:')), 'gpu line');
      }
      if (kind === 'window' && !host.log.some((l) => /^gpu:.*driver=llvmpipe/.test(l))) {
        throw new Error(`not on lavapipe\n${host.log.join('\n')}`);
      }
      await app.frame();
    } catch (error) {
      await app.close();
      throw error;
    }
    return app;
  }

  get log(): string[] {
    return this.host.log;
  }

  /** The same process, addressing another window: 0 is the first, others in order of opening. */
  inWindow(index: number): App {
    return new App(this.host, index);
  }

  request(command: Record<string, unknown>): Promise<unknown> {
    return this.host.request({ window: this.windowIndex, ...command });
  }

  node(id: string): Node {
    return new Node(this, id);
  }

  async nodes(prefix: string): Promise<NodeInfo[]> {
    return (await this.request({ cmd: 'nodes', prefix })) as NodeInfo[];
  }

  async find(id: string): Promise<NodeInfo | null> {
    return (await this.request({ cmd: 'find', node: id })) as NodeInfo | null;
  }

  async mouse(
    type: 'move' | 'down' | 'up',
    x: number,
    y: number,
    modifiers: Modifier[] = [],
    clicks = 1,
    button: Button = 'left',
  ): Promise<void> {
    await this.request({ cmd: 'mouse', type, x, y, modifiers, clicks, button });
  }

  /** `dx` and `dy` as in a DOM wheel event: positive scrolls right and down. */
  async wheel(
    x: number,
    y: number,
    dx: number,
    dy: number,
    modifiers: Modifier[] = [],
  ): Promise<void> {
    await this.request({ cmd: 'wheel', x, y, dx, dy, modifiers });
  }

  async resize(width: number, height: number): Promise<void> {
    await this.request({ cmd: 'resize', width, height });
  }

  async press(chord: string): Promise<boolean> {
    return (await this.request({ cmd: 'key', key: chord })) as boolean;
  }

  async type(text: string): Promise<void> {
    await this.request({ cmd: 'text', text });
  }

  async clipboard(): Promise<string | null> {
    return (await this.request({ cmd: 'clipboard' })) as string | null;
  }

  async setClipboard(text: string): Promise<void> {
    await this.request({ cmd: 'set_clipboard', text });
  }

  /** Ctrl-C on an emptied clipboard, so an unhandled chord reads as ''. */
  async keyboardCopy(): Promise<string> {
    await this.setClipboard('');
    await this.press('ctrl-c');
    return (await this.clipboard()) ?? '';
  }

  async frame(): Promise<void> {
    await this.request({ cmd: 'frame' });
  }

  async close(): Promise<void> {
    await this.host.close();
  }
}

export class Node {
  constructor(
    private readonly app: App,
    readonly id: string,
  ) {}

  // Polls until the node exists, as Playwright's locator does.
  async waitVisible(): Promise<NodeInfo> {
    const end = Date.now() + WAIT_MS;
    for (;;) {
      const info = await this.app.find(this.id);
      if (info) return info;
      if (Date.now() > end) throw new Error(`${this.id} not visible\n${this.app.log.join('\n')}`);
      await sleep(POLL_MS);
    }
  }

  async text(): Promise<string> {
    return (await this.waitVisible()).text;
  }

  // Waits for a still box, then moves, presses and releases the button at its centre.
  async click({
    modifiers = [],
    clicks = 1,
    button = 'left',
  }: {
    modifiers?: Modifier[];
    clicks?: 1 | 2;
    button?: Button;
  } = {}): Promise<void> {
    let info = await this.waitVisible();
    for (let settled = false; !settled; ) {
      const next = await this.waitVisible();
      settled = next.x === info.x && next.y === info.y && next.w === info.w && next.h === info.h;
      info = next;
    }
    const x = info.x + info.w / 2;
    const y = info.y + info.h / 2;
    await this.app.mouse('move', x, y, modifiers);
    for (let count = 1; count <= clicks; count++) {
      await this.app.mouse('down', x, y, modifiers, count, button);
      await this.app.mouse('up', x, y, modifiers, count, button);
    }
    await this.app.frame();
  }
}

export const launch = (example: string, args: string[] = [], env: Record<string, string> = {}) =>
  App.launch(example, args, env);
