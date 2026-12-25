/** The `kira-testhost` process and its wire (`docs/architecture/gpui-testing.md`): one JSON object
 * per line, one reply per request, in order. Nothing here polls or sleeps. */
import { type ChildProcessWithoutNullStreams, spawn } from 'node:child_process';

export interface Rect {
  x: number;
  y: number;
  w: number;
  h: number;
}

interface TextRun {
  start: number;
  end: number;
  color: string;
  /** Where a part of the text is set differently from `font`. */
  weight?: number;
  size?: number;
  family?: string;
}

export interface TextNode {
  text: string;
  box: Rect;
  clip: Rect | null;
  /** What is painted stops short of `text`. */
  truncated?: boolean;
  runs?: TextRun[];
  /** Repeats part of a sibling's text, for the mark over that range. */
  echo?: boolean;
  /** What is drawn where `text` is not: capitals. */
  shown?: string;
  /** What a text field shows: the field's value, never content a spec reads. */
  field?: boolean;
  /** Web only: fills of unnamed elements between the mark and this text, outermost first. */
  veil?: string[];
  font?: { size: number; weight: number; family: string };
  /** Where the glyphs are, which `box` may be wider than; absent for several lines. */
  ink?: { x: number; w: number };
  align?: 'center' | 'right';
}

export interface MarkNode {
  n: number;
  testid?: string;
  attrs?: Record<string, string>;
  role?: string;
  label?: string;
  value?: string;
  placeholder?: string;
  selected?: boolean;
  expanded?: boolean;
  level?: number;
  checked?: 'true' | 'false' | 'mixed';
  disabled?: boolean;
  focused?: boolean;
  /** GPUI: laid out, but hidden from the user, as the web's `display: none`. */
  hidden?: boolean;
  box: Rect;
  clip: Rect | null;
  background?: string;
  border?: string;
  /** What is painted behind the mark; only a look run has it. */
  under?: string;
  /** Web only: fills of unnamed elements between the parent mark and this one. */
  veil?: string[];
  /** Left out of the compare, as a picture's `mask` leaves it out. */
  /** Set on GPUI in a look run: laid out, but not drawn. */
  clear?: boolean;
  masked?: boolean;
  /** One corner radius, or top left, top right, bottom right, bottom left. */
  radius?: number | number[];
  /** What an icon paints with; only a mark with one has it. */
  ink?: string;
  /** Effective alpha; absent when opaque. */
  opacity?: number;
  /** Each side that draws a border, width in logical px. */
  borders?: Partial<Record<'top' | 'right' | 'bottom' | 'left', { width: number; color: string }>>;
  scroll?: { left: number; top: number; width: number; height: number };
  children?: Array<MarkNode | TextNode>;
}

interface OpenCall {
  id: number;
  method: string;
  args: unknown[];
}

export type StreamEvent =
  | { stream: number; opened: string }
  | { stream: number; data: string }
  | { stream: number; closed: true };

interface HostError {
  kind: string;
  message: string;
}

export interface Reply {
  id: number;
  result?: unknown;
  error?: HostError;
  calls?: OpenCall[];
  cancelled?: number[];
  streams?: StreamEvent[];
  tree?: MarkNode;
  errors?: HostError[];
  rawText?: string[];
}

export class HostFailure extends Error {
  constructor(
    readonly kind: string,
    message: string,
  ) {
    super(message);
    this.name = 'HostFailure';
  }
}

const LOG_LINES = 40;

export interface TestHost {
  readonly exited: boolean;
  /** That the process ended, with the last lines it wrote. */
  exitMessage(): string;
  /** Writes one request and resolves with its reply, errors included. */
  request(cmd: string, fields?: Record<string, unknown>): Promise<Reply>;
  close(): Promise<void>;
}

export function startHost(command: string, args: readonly string[]): TestHost {
  const proc: ChildProcessWithoutNullStreams = spawn(command, [...args]);
  const pending = new Map<number, { done: (r: Reply) => void; fail: (e: Error) => void }>();
  const log: string[] = [];
  let nextId = 1;
  let exited = false;
  let buffer = '';
  const note = (line: string): void => {
    log.push(line);
    if (log.length > LOG_LINES) log.shift();
  };
  const take = (line: string): void => {
    if (!line.startsWith('{')) {
      note(line);
      return;
    }
    const reply = JSON.parse(line) as Reply;
    const waiting = pending.get(reply.id);
    pending.delete(reply.id);
    if (waiting) waiting.done(reply);
    else note(line);
  };
  proc.stdout.setEncoding('utf8');
  proc.stdout.on('data', (chunk: string) => {
    buffer += chunk;
    for (let at = buffer.indexOf('\n'); at >= 0; at = buffer.indexOf('\n')) {
      take(buffer.slice(0, at));
      buffer = buffer.slice(at + 1);
    }
  });
  proc.stderr.setEncoding('utf8');
  proc.stderr.on('data', (chunk: string) => {
    for (const line of chunk.split('\n')) if (line) note(line);
  });
  // A write after the process died fails here; `end` reports it.
  proc.stdin.on('error', () => {});
  const exitMessage = (): string => `kira-testhost exited\n${log.join('\n')}`;
  const closed = new Promise<void>((done) => {
    const end = (): void => {
      exited = true;
      for (const waiting of pending.values()) {
        waiting.fail(new HostFailure('closed', exitMessage()));
      }
      pending.clear();
      done();
    };
    proc.on('close', end);
    proc.on('error', (error) => {
      note(error.message);
      end();
    });
  });

  return {
    get exited() {
      return exited;
    },
    exitMessage,
    request(cmd, fields) {
      if (exited) {
        return Promise.reject(new HostFailure('closed', exitMessage()));
      }
      const id = nextId++;
      return new Promise((done, fail) => {
        pending.set(id, { done, fail });
        proc.stdin.write(`${JSON.stringify({ id, cmd, ...fields })}\n`);
      });
    },
    async close() {
      proc.stdin.end();
      // The host quits at end of input; one that does not is stopped.
      const timer = setTimeout(() => proc.kill(), 5_000);
      await closed;
      clearTimeout(timer);
    },
  };
}
