// Drives a GPUI example through its automation hook (harness/src/hook.rs): the example runs under
// Xvfb on lavapipe via `scripts/run-headless.sh --serve`, and every mouse and key event reaches the
// app through the window's own input path. Nothing here calls into the example's code.

import type { Subprocess } from 'bun';

export type Modifier = 'shift' | 'ctrl' | 'alt' | 'cmd';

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
}

const SCRIPT = `${import.meta.dir}/../scripts/run-headless.sh`;
const POLL_MS = 50;
const WAIT_MS = 15_000;

const sleep = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));

interface Pending {
  resolve: (value: unknown) => void;
  reject: (error: Error) => void;
}

export class App {
  private readonly pending = new Map<number, Pending>();
  private nextId = 1;
  private exited = false;
  readonly log: string[] = [];

  private constructor(private readonly proc: Subprocess<'pipe', 'pipe', 'pipe'>) {}

  static async launch(
    example: string,
    args: string[] = [],
    env: Record<string, string> = {},
  ): Promise<App> {
    const proc = Bun.spawn(['sh', SCRIPT, '--serve', example, '--', ...args], {
      stdin: 'pipe',
      stdout: 'pipe',
      stderr: 'pipe',
      env: { ...process.env, ...env },
    });
    const app = new App(proc);
    void app.readStdout();
    void app.readStderr();
    void proc.exited.then(() => {
      app.exited = true;
      for (const p of app.pending.values()) {
        p.reject(new Error(`${example} exited\n${app.log.join('\n')}`));
      }
      app.pending.clear();
    });
    try {
      await app.waitFor(() => app.log.some((l) => l.startsWith('gpu:')), 'gpu line');
      if (!app.log.some((l) => l.startsWith('gpu:') && l.includes('driver=llvmpipe'))) {
        throw new Error(`not on lavapipe\n${app.log.join('\n')}`);
      }
      await app.request({ cmd: 'frame' });
    } catch (error) {
      await app.close();
      throw error;
    }
    return app;
  }

  private async readStdout(): Promise<void> {
    let buffer = '';
    const decoder = new TextDecoder();
    for await (const chunk of this.proc.stdout) {
      buffer += decoder.decode(chunk, { stream: true });
      let newline = buffer.indexOf('\n');
      while (newline >= 0) {
        this.line(buffer.slice(0, newline));
        buffer = buffer.slice(newline + 1);
        newline = buffer.indexOf('\n');
      }
    }
  }

  private async readStderr(): Promise<void> {
    const decoder = new TextDecoder();
    for await (const chunk of this.proc.stderr) {
      for (const l of decoder.decode(chunk).split('\n')) if (l) this.log.push(l);
    }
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

  private async waitFor(done: () => boolean, what: string): Promise<void> {
    const end = Date.now() + WAIT_MS * 2;
    while (!done()) {
      if (this.exited) throw new Error(`exited while waiting for ${what}\n${this.log.join('\n')}`);
      if (Date.now() > end) throw new Error(`timeout waiting for ${what}\n${this.log.join('\n')}`);
      await sleep(POLL_MS);
    }
  }

  request(command: Record<string, unknown>): Promise<unknown> {
    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
      this.proc.stdin.write(`${JSON.stringify({ id, ...command })}\n`);
      this.proc.stdin.flush();
    });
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
  ): Promise<void> {
    await this.request({ cmd: 'mouse', type, x, y, modifiers, clicks });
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

  async frame(): Promise<void> {
    await this.request({ cmd: 'frame' });
  }

  async close(): Promise<void> {
    if (!this.exited) {
      this.proc.stdin.end();
      await Promise.race([this.proc.exited, sleep(5_000)]);
    }
    if (!this.exited) this.proc.kill();
    await this.proc.exited;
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

  // Waits for a still box, then moves, presses and releases the left button at its centre.
  async click({
    modifiers = [],
    clicks = 1,
  }: {
    modifiers?: Modifier[];
    clicks?: 1 | 2;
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
      await this.app.mouse('down', x, y, modifiers, count);
      await this.app.mouse('up', x, y, modifiers, count);
    }
    await this.app.frame();
  }
}

export const launch = (example: string, args: string[] = [], env: Record<string, string> = {}) =>
  App.launch(example, args, env);
