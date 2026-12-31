/** The GPUI driver: one `kira-testhost` context per test behind the `UiPage` surface. Backend calls
 * and streams the host reports are answered by the in-page mocks; time is virtual, so
 * a wait is a jump to the next timer and nothing sleeps. */
import type { Locator, Page } from '@playwright/test';
import type { Element } from 'domhandler';
import type { CallAnswer, CallMatcher } from './calls.ts';
import { httpReplyOf, missingSnapshotAnswer } from './calls.ts';
import {
  HostFailure,
  type MarkNode,
  type Reply,
  type StreamEvent,
  type TestHost,
  type TextNode,
} from './host.ts';
import { registerDriver, type ServiceAnswer, type UiDriverOps, type UiReport } from './ops.ts';
import { createRealm, createTimers, type MockSocket, type Realm, type Timers } from './realm.ts';
import {
  checkOptions,
  checkRoleOptions,
  type Doc,
  documentOf,
  elementsOf,
  type Filter,
  innerText,
  isMarkAttribute,
  isVisibleMark,
  type RoleOptions,
  resolve,
  type Step,
  textContent,
  textsOf,
  type Visibility,
  visibilityOf,
} from './selectors.ts';
import { styleOf } from './style.ts';
import type {
  Opts,
  UiBox,
  UiConsoleMessage,
  UiLocator,
  UiLocatorFilter,
  UiLocatorOptions,
  UiPage,
  UiSize,
} from './surface';

export const CLIPPED = 'laid out but clipped out of view: neither visible nor hidden on GPUI';

/** Virtual time an action waits for its target. */
const ACTION_TIMEOUT = 60_000;
/** A mock timer is reached in steps this long, so a host timer between is not jumped over. */
const STEP = 50;
const MAX_JUMPS = 20_000;

export interface OpenOptions {
  view: string;
  viewport: UiSize;
  now: number;
  windowKey: string;
  timezone?: string;
  locale?: string;
  /** The app takes itself to run on macOS. */
  mac?: boolean;
  /** Lets `screenshot` draw the window. */
  pixels?: boolean;
}

interface Delivery {
  matcher: CallMatcher;
  channel: string;
  args: unknown;
  answer: CallAnswer;
}

type Answer = { kind: 'answer'; call: number; response: Response };

type Outbound =
  | Answer
  | { kind: 'emit'; name: string; data: unknown }
  | { kind: 'stream'; fields: Record<string, unknown> };

type Modifier = 'shift' | 'ctrl' | 'alt' | 'cmd';

const SECONDARY: Modifier = process.platform === 'darwin' ? 'cmd' : 'ctrl';

// Specs report macOS to the app, so their Meta is its shortcut modifier.
const MODIFIERS: Readonly<Record<string, string>> = {
  Shift: 'shift',
  Control: 'ctrl',
  Alt: 'alt',
  Meta: 'secondary',
  ControlOrMeta: 'secondary',
};

const KEY_NAMES: Readonly<Record<string, string>> = {
  ArrowUp: 'up',
  ArrowDown: 'down',
  ArrowLeft: 'left',
  ArrowRight: 'right',
  ' ': 'space',
  ContextMenu: 'menu',
};

/** A Playwright key chord as a GPUI one. */
function chordOf(key: string, secondary: Modifier, held: ReadonlySet<string> = new Set()): string {
  const parts = key === '+' ? ['+'] : key.split(/(?<=[^+])\+/);
  const name = parts.pop() as string;
  const modifiers = new Set([...held, ...parts].map((m) => MODIFIERS[m] ?? m.toLowerCase()));
  if (name.length === 1 && name !== name.toLowerCase() && modifiers.size === 0) {
    modifiers.add('shift');
  }
  // The host reads `secondary` as its own; text fields keep the host's chords either way.
  const named = [...modifiers].map((m) => (m === 'secondary' && secondary === 'cmd' ? 'cmd' : m));
  return [...named, KEY_NAMES[name] ?? name.toLowerCase()].join('-');
}

const pointerModifiers = (held: Iterable<string>, secondary: Modifier): Modifier[] =>
  [...held].map((key) => {
    const name = MODIFIERS[key] ?? key.toLowerCase();
    return name === 'secondary' ? secondary : (name as Modifier);
  });

const uiBox = (mark: MarkNode): UiBox => ({
  x: mark.box.x,
  y: mark.box.y,
  width: mark.box.w,
  height: mark.box.h,
});

const excerpt = (doc: Doc): string => {
  const lines: string[] = [];
  const walk = (element: Element, depth: number): void => {
    const mark = doc.mark(element);
    const attrs = Object.entries(element.attribs)
      .filter(([name]) => name !== 'data-testid')
      .map(([name, value]) => ` ${name}=${JSON.stringify(value)}`)
      .join('');
    const own = (mark.children ?? [])
      .flatMap((c) => ('text' in c && !c.field ? [c.text] : []))
      .join(' ');
    lines.push(
      `${'  '.repeat(depth)}${mark.testid ?? '(root)'}${attrs}${own ? ` ${JSON.stringify(own)}` : ''}`,
    );
    for (const child of elementsOf(element)) walk(child, depth + 1);
  };
  walk(doc.root, 0);
  return lines.slice(0, 60).join('\n');
};

/** The content size of a box that does not scroll, as a browser reports it: how far its content
 * reaches. A leaf whose text is cut reports one pixel over, the natural width being unknown. */
function overflowOf(mark: MarkNode): { left: number; top: number; width: number; height: number } {
  let right = mark.box.x + mark.box.w;
  let bottom = mark.box.y + mark.box.h;
  const visit = (node: MarkNode | TextNode) => {
    if (!('n' in node) && node.field) return;
    right = Math.max(right, node.box.x + node.box.w);
    bottom = Math.max(bottom, node.box.y + node.box.h);
    if ('n' in node) node.children?.forEach(visit);
  };
  mark.children?.forEach(visit);
  const leaf = mark.children?.every((child) => !('n' in child)) ?? false;
  const cut = leaf && (mark.children ?? []).some((c) => !('n' in c) && !c.field && c.truncated);
  if (cut) right = Math.max(right, mark.box.x + mark.box.w + 1);
  return { left: 0, top: 0, width: right - mark.box.x, height: bottom - mark.box.y };
}

export class GpuiSession {
  readonly page: GpuiPage;
  readonly timers: Timers = createTimers();
  readonly blank: boolean;
  /** Logged errors and panics, drained by `report`. */
  private readonly errors: string[] = [];
  private readonly rawText = new Set<string>();
  private readonly consoleListeners: Array<(message: UiConsoleMessage) => unknown> = [];
  private readonly errorListeners: Array<(error: Error) => unknown> = [];
  private matcher: CallMatcher | undefined;
  private fqnToChannel: Readonly<Record<string, string>> = {};
  private readonly services: Array<{ prefix: string; answer: ServiceAnswer }> = [];
  private readonly scripts: string[] = [];
  private storage: Record<string, string> = {};
  private realm: Realm;
  private options: OpenOptions | undefined;
  private tree: MarkNode | undefined;
  private doc: Doc | undefined;
  private dead = false;
  private pumping = false;
  private readonly aborts = new Map<number, AbortController>();
  /** Answers, events and stream bytes on their way to the app, in the order the mocks made them. */
  private readonly queue: Outbound[] = [];
  /** What views before a reload left behind. */
  private readonly leaks: string[] = [];
  private readonly sockets = new Map<number, { socket: MockSocket; waiting: string[] }>();
  private readonly deliveries = new WeakMap<Response, Delivery>();

  constructor(
    private readonly host: TestHost,
    /** Where errors of the app go besides `report`: the fixtures' `consoleErrors`. */
    private readonly errorSink: string[],
    options: { blank?: boolean } = {},
  ) {
    this.blank = options.blank ?? false;
    this.realm = this.newRealm();
    this.page = new GpuiPage(this);
    registerDriver(this.page, this.driverOps());
  }

  // ---- lifecycle

  private newRealm(): Realm {
    const realm = createRealm({
      timers: this.timers,
      fetch: (input, init) => this.carry(input, init),
      emit: (name, data) => void this.queue.push({ kind: 'emit', name, data }),
    });
    for (const script of this.scripts) realm.addScript(script);
    return realm;
  }

  /** The app's shortcut modifier, as the platform it was opened as has it. */
  get secondary(): Modifier {
    return this.options?.mac ? 'cmd' : SECONDARY;
  }

  async open(options: OpenOptions): Promise<void> {
    this.options = options;
    this.dead = false;
    this.tree = undefined;
    this.doc = undefined;
    const { viewport, ...rest } = options;
    // The app's clock goes on over a reload.
    await this.send('open', { ...rest, ...viewport, now: this.wallTime, storage: this.storage });
    await this.pump();
  }

  /** As a browser reload: a fresh view and fresh in-page mocks, the same backend. */
  async reopen(windowKey?: string): Promise<void> {
    const options = this.options;
    if (!options) throw new Error('reload before the app was opened');
    this.leaks.push(...(await this.endContext()));
    this.aborts.clear();
    this.sockets.clear();
    this.queue.length = 0;
    // The old view's mocks are gone, so are their timers.
    this.timers.clearAll();
    this.realm = this.newRealm();
    await this.open({ ...options, windowKey: windowKey ?? options.windowKey });
  }

  /** Takes what the app wrote to storage, so the next view reads it. */
  private async endContext(): Promise<string[]> {
    if (this.dead || this.host.exited) return [];
    let reply: Reply;
    try {
      reply = await this.send('close');
    } catch (error) {
      // A host that died here is reported by `close`.
      if (this.host.exited) return [];
      throw error;
    }
    const result = reply.result as
      | { leaks?: string[]; storage?: Record<string, string> }
      | undefined;
    if (result?.storage) this.storage = result.storage;
    return result?.leaks ?? [];
  }

  /** Ends the context and returns everything that must fail the test. */
  async close(): Promise<string[]> {
    const leaks = [...this.leaks, ...(this.options ? await this.endContext() : [])];
    const died = this.options && this.host.exited ? [this.host.exitMessage()] : [];
    this.dead = true;
    const report = this.report();
    return [
      ...died,
      ...report.misses.map((channel) => `no mock answers ${channel}`),
      ...report.errors.map((message) => `app error: ${message}`),
      ...report.rawText.map((text) => `text no mark records: ${JSON.stringify(text)}`),
      ...leaks.map((leak) => `leak: ${leak}`),
    ];
  }

  report(): UiReport {
    const report: UiReport = {
      misses: (this.matcher?.misses().splice(0) ?? []).map((miss) => miss.channel),
      errors: this.errors.splice(0),
      rawText: [...this.rawText],
    };
    this.rawText.clear();
    return report;
  }

  // ---- wire

  /** One request; its reply's events are taken in before it returns. */
  longest = 0;

  async send(cmd: string, fields?: Record<string, unknown>): Promise<Reply> {
    if (this.dead) throw new HostFailure('closed', `${cmd}: the app context ended`);
    const sent = performance.now();
    const reply = await this.host.request(cmd, fields);
    // Opening a context builds the app: that is a start, not a stall. A batch's stall is its
    // slowest answer's, which the host times.
    const batch = reply.result as { slowestMs?: number } | null | undefined;
    if (cmd !== 'open') {
      const took = cmd === 'answers' ? (batch?.slowestMs ?? 0) : performance.now() - sent;
      this.longest = Math.max(this.longest, took);
    }
    this.absorb(reply);
    if (!reply.error) return reply;
    // A panic ends the context and is one of the errors; as in a browser, the action that ran
    // into it does not reject.
    if (reply.error.kind !== 'panic') throw new HostFailure(reply.error.kind, reply.error.message);
    this.dead = true;
    if (!reply.errors?.some((e) => e.kind === 'panic')) this.fault(reply.error);
    return reply;
  }

  private fault(error: { kind: string; message: string }): void {
    this.errors.push(error.message);
    this.errorSink.push(error.message);
    if (error.kind === 'panic') {
      for (const listener of this.errorListeners) listener(new Error(error.message));
    } else {
      const message = { type: () => 'error', text: () => error.message };
      for (const listener of this.consoleListeners) listener(message);
    }
  }

  private absorb(reply: Reply): void {
    if (reply.tree) {
      this.tree = reply.tree;
      this.doc = undefined;
    }
    for (const error of reply.errors ?? []) this.fault(error);
    for (const text of reply.rawText ?? []) this.rawText.add(text);
    for (const id of reply.cancelled ?? []) {
      this.aborts.get(id)?.abort();
      this.aborts.delete(id);
    }
    for (const call of reply.calls ?? []) this.dispatch(call.id, call.method, call.args);
    for (const event of reply.streams ?? []) this.stream(event);
  }

  document(): Doc {
    this.doc ??= documentOf(this.tree ?? { n: 0, box: ZERO, clip: null });
    return this.doc;
  }

  // ---- calls and streams

  private fqnOf(method: string): string {
    const known = Object.keys(this.fqnToChannel)[0];
    return known ? `${known.slice(0, known.lastIndexOf('/') + 1)}bridge.${method}` : method;
  }

  private dispatch(id: number, method: string, args: unknown[]): void {
    const abort = new AbortController();
    this.aborts.set(id, abort);
    const body = { object: 0, method: 0, args: { methodName: this.fqnOf(method), args } };
    this.realm
      .fetch('/wails/runtime', { method: 'POST', body: JSON.stringify(body), signal: abort.signal })
      .then(
        (response) => void this.queue.push({ kind: 'answer', call: id, response }),
        (error: unknown) => {
          if (!abort.signal.aborted) this.fault({ kind: 'log', message: String(error) });
        },
      );
  }

  /** The `fetch` under the in-page mocks: it answers from the mocked calls. */
  private async carry(_input: unknown, init?: RequestInit): Promise<Response> {
    const { args } = JSON.parse(String(init?.body)) as {
      args: { methodName: string; args?: unknown[] };
    };
    const channel = this.fqnToChannel[args.methodName];
    const first = args.args?.[0];
    const matcher = this.matcher;
    // The last one served wins, as with Playwright's routes.
    const service = this.services.findLast((s) => args.methodName.startsWith(s.prefix));
    if (service) {
      const served = await service.answer(args.methodName.slice(service.prefix.length), first);
      const reply = httpReplyOf(served);
      return new Response(reply.body, { status: reply.status });
    }
    let answer: CallAnswer;
    if (!channel || !matcher) {
      const method = args.methodName;
      // A miss of the matcher fails the test and is written to the call trace.
      if (matcher) answer = matcher.unmapped(method, first);
      else {
        this.errors.push(`no mock answers ${method}`);
        answer = missingSnapshotAnswer(method, first);
      }
    } else {
      const outcome = matcher.call(channel, first);
      answer = outcome.kind === 'held' ? await outcome.answer : outcome;
    }
    const { status, body } = httpReplyOf(answer);
    const response = new Response(body, { status });
    if (channel && matcher) {
      this.deliveries.set(response, { matcher, channel, args: first, answer });
    }
    return response;
  }

  private stream(event: StreamEvent): void {
    if ('opened' in event) {
      const socket = this.realm.openSocket(event.opened);
      if (!socket) {
        this.fault({ kind: 'log', message: `no mock serves the stream "${event.opened}"` });
        return;
      }
      const entry = { socket, waiting: [] as string[] };
      this.sockets.set(event.stream, entry);
      const send = (fields: Record<string, unknown>): void =>
        void this.queue.push({ kind: 'stream', fields: { stream: event.stream, ...fields } });
      socket.onmessage = ({ data }) => send({ data: Buffer.from(data).toString('base64') });
      socket.onclose = () => send({ close: true });
      socket.onopen = () => {
        for (const text of entry.waiting.splice(0)) socket.send(text);
      };
      return;
    }
    const entry = this.sockets.get(event.stream);
    if (!entry) return;
    if ('closed' in event) {
      this.sockets.delete(event.stream);
      entry.socket.onclose = null;
      entry.socket.close();
      return;
    }
    const text = Buffer.from(event.data, 'base64').toString('utf8');
    if (entry.socket.readyState === 1) entry.socket.send(text);
    else entry.waiting.push(text);
  }

  /** The answers ready at the head of the queue go as one request. The app still takes them one
   * by one, and nothing is sent that would not have been sent back to back. */
  private async answer(first: Answer): Promise<void> {
    const ready = [first];
    while (this.queue[0]?.kind === 'answer') ready.push(this.queue.shift() as Answer);
    const sent: { response: Response; answer: Record<string, unknown> }[] = [];
    for (const { call, response } of ready) {
      if (!this.aborts.delete(call)) continue;
      const body = JSON.parse((await response.text()) || 'null') as unknown;
      const answer = response.ok
        ? { call, result: body }
        : { call, error: (body as { cause: unknown }).cause };
      sent.push({ response, answer });
    }
    if (sent.length === 0) return;
    const reply = await this.send('answers', { answers: sent.map((s) => s.answer) });
    const result = reply.result as { cancelled?: number[] } | null | undefined;
    for (const { response, answer } of sent) {
      if (result?.cancelled?.includes(answer.call as number)) continue;
      const delivery = this.deliveries.get(response);
      if (delivery) {
        await delivery.matcher.delivered(delivery.channel, delivery.args, delivery.answer);
      }
    }
  }

  /** Delivers answers, events, stream bytes and due mock timers until none is left: what stays open
   * is held by the spec or waits for time. */
  async pump(): Promise<void> {
    if (this.pumping) return;
    this.pumping = true;
    try {
      for (let i = 0; i < MAX_JUMPS; i++) {
        // Lets the mocks' promises and microtasks run.
        await new Promise((done) => setImmediate(done));
        if (this.dead) return;
        const next = this.queue.shift();
        if (next?.kind === 'answer') await this.answer(next);
        else if (next?.kind === 'emit') {
          // The app holds one window, so an event sent to a page is that window's.
          await this.send('emit', {
            channel: next.name,
            payload: next.data ?? null,
            window: this.options?.windowKey,
          });
        } else if (next) await this.send('stream', next.fields);
        else if (!this.timers.runDue()) return;
      }
      throw new Error('the app and its mocks never come to rest');
    } finally {
      this.pumping = false;
    }
  }

  // ---- time

  async advance(ms: number): Promise<void> {
    await this.pump();
    for (let left = ms; left > 0 && !this.dead; ) {
      const timer = this.timers.nextDelay();
      const step = timer === null ? left : Math.max(1, Math.min(left, timer, STEP));
      this.timers.pass(step);
      await this.send('clock', { advance: step });
      await this.pump();
      left -= step;
    }
  }

  /** To the next timer of the app or a mock; `null` when neither has one. */
  private async jump(): Promise<number | null> {
    const timer = this.timers.nextDelay();
    if (timer !== null) {
      const step = Math.max(1, Math.min(timer, STEP));
      await this.advance(step);
      return step;
    }
    const reply = await this.send('clock', { next: true });
    const advanced = (reply.result as { advanced?: number } | null | undefined)?.advanced;
    if (typeof advanced !== 'number') return null;
    this.timers.pass(advanced);
    await this.pump();
    return advanced;
  }

  /** Checks, else jumps to the next timer and checks again, until `timeout` of virtual time or no
   * timer is left. Returns the last check. */
  async until<R extends { ok: boolean }>(check: () => R | Promise<R>, timeout: number): Promise<R> {
    await this.pump();
    let result = await check();
    let waited = 0;
    for (let i = 0; !result.ok && waited < timeout && !this.dead && i < MAX_JUMPS; i++) {
      const passed = await this.jump();
      if (passed === null) break;
      waited += passed;
      result = await check();
    }
    return result;
  }

  // ---- input

  /**
   * Scrolls by one event per axis, each a gesture of its own: a view holds a trackpad gesture to
   * one axis, and would drop the other.
   */
  async wheel(x: number, y: number, dx: number, dy: number): Promise<void> {
    for (const [sideways, down] of [
      [dx, 0],
      [0, dy],
    ] as const) {
      if (!sideways && !down) continue;
      await this.input('wheel', { x, y, dx: sideways, dy: down, phase: 'started' });
    }
  }

  async input(cmd: string, fields: Record<string, unknown>): Promise<Reply> {
    await this.pump();
    const reply = await this.send(cmd, fields);
    await this.pump();
    return reply;
  }

  // ---- driver seam

  private driverOps(): UiDriverOps {
    const locator = (value: UiLocator): GpuiLocator => value as unknown as GpuiLocator;
    return {
      style: async (target, property) => {
        if (property !== 'cursor') return styleOf((await locator(target).one()).mark, property);
        // The pointer is the window's answer where the mouse stands, not the mark's.
        await locator(target).hover();
        const reply = await this.input('cursor', {});
        return (reply.result as { cursor: string }).cursor;
      },
      scrollRead: async (target) => {
        const { mark } = await locator(target).one();
        return {
          ...(mark.scroll ?? overflowOf(mark)),
          clientWidth: mark.box.w,
          clientHeight: mark.box.h,
        };
      },
      scrollTo: (target, to) => locator(target).scrollTo(to),
      // Advances are taken as equal, which holds for the monospace editor text this is for.
      wordPoint: async (target, word) => {
        const { mark } = await locator(target).one();
        const line = textsOf(mark).find((node) => node.text.includes(word));
        if (!line) return null;
        const middle = line.text.indexOf(word) + word.length / 2;
        const { x, y, w, h } = line.box;
        return { x: x + (w * middle) / line.text.length, y: y + h / 2 };
      },
      insideAt: async (target, x, y) => {
        const { mark } = await locator(target).one();
        const under = async (node: MarkNode): Promise<boolean> => {
          for (const child of node.children ?? []) {
            if ('text' in child) continue;
            const reply = await this.send('hit', { node: child.n, x, y });
            if ((reply.result as { hit: boolean }).hit || (await under(child))) return true;
          }
          return false;
        };
        return under(mark);
      },
      stalls: {
        reset: () => {
          this.longest = 0;
        },
        longestMs: () => this.longest,
      },
      pseudoLocale: async () => void (await this.input('pseudolocale', {})),
      holdWork: async () => void (await this.input('holdwork', {})),
      retention: async () => {
        const reply = await this.input('retention', {});
        return (reply.result as { live: Record<string, number> }).live;
      },
      draws: async () => {
        const reply = await this.input('draws', {});
        return (reply.result as { draws: number }).draws;
      },
      markTree: async (target) => {
        if (target) return (await locator(target).one()).mark;
        await this.pump();
        return this.document().mark(this.document().root);
      },
      screenshot: async (path) => void (await this.input('screenshot', { path })),
      clipboardRead: async () => {
        const reply = await this.input('clipboard', {});
        return (reply.result as { text: string | null }).text ?? '';
      },
      clipboardWrite: async (_page, text) => void (await this.input('clipboard', { text })),
      blurFocused: async () => void (await this.input('blur', {})),
      selectedText: async () => {
        const reply = await this.input('selection', {});
        return (reply.result as { text: string }).text;
      },
      settle: async (_page, _reason, ms) => {
        if (ms !== undefined) await this.advance(ms);
        else await this.pump();
      },
      inMockPage: async <A, R>(run: (arg: A) => R | Promise<R>, arg: A): Promise<R> => {
        const result = await this.realm.evaluate(run as (value: never) => unknown, arg);
        await this.pump();
        return result as R;
      },
      now: async () => this.wallTime,
      pressHoldingFocus: async (locator) => {
        const box = await locator.boundingBox();
        if (!box) throw new Error(`${locator}: nothing to press`);
        const at = { x: box.x + box.width / 2, y: box.y + box.height / 2, hold_focus: true };
        await this.input('mouse', { type: 'down', ...at });
        await this.input('mouse', { type: 'up', ...at });
      },
      windowActive: async (active) => {
        await this.input('activate', { active });
      },
      clipboardReset: async () => {
        // Before the first view there is nothing to forget.
        if (this.options) await this.input('clipboard', { text: '' });
      },
      addMockScript: async (run, arg) => {
        const given = arg === undefined ? '' : JSON.stringify(arg);
        const script = typeof run === 'string' ? run : `(${run.toString()})(${given})`;
        this.scripts.push(script);
        this.realm.addScript(script);
        if (this.options) await this.pump();
      },
      presetStorage: (entries) => {
        this.storage = { ...this.storage, ...entries };
      },
      storedItems: async () => {
        const { result } = await this.send('storage');
        return result as Record<string, string>;
      },
      storedItem: async (key) => {
        const { result } = await this.send('storage');
        return (result as Record<string, string>)[key] ?? null;
      },
      serveService: (prefix, answer) => void this.services.push({ prefix, answer }),
      serveCalls: (matcher, fqnToChannel) => {
        this.matcher = matcher;
        this.fqnToChannel = fqnToChannel;
      },
      emit: async (name, data) => {
        this.queue.push({ kind: 'emit', name, data });
        await this.pump();
      },
      // The app subscribes as it opens; a settled app has.
      listenerReady: () => this.pump(),
      report: async () => {
        await this.pump();
        return this.report();
      },
    };
  }

  listen(event: string, listener: (value: never) => unknown): void {
    if (event === 'console') {
      this.consoleListeners.push(listener as (message: UiConsoleMessage) => unknown);
    } else if (event === 'pageerror') {
      this.errorListeners.push(listener as (error: Error) => unknown);
    } else throw new Error(`page.on("${event}") has no meaning on GPUI`);
  }

  get windowSize(): UiSize | null {
    return this.options?.viewport ?? null;
  }

  set windowSize(size: UiSize) {
    if (this.options) this.options = { ...this.options, viewport: size };
  }

  get wallTime(): number {
    return (this.options?.now ?? Date.now()) + this.timers.now;
  }
}

const ZERO = { x: 0, y: 0, w: 0, h: 0 };

interface Found {
  doc: Doc;
  element: Element;
  mark: MarkNode;
}

const CLICK_OPTIONS = [
  'button',
  'clickCount',
  'modifiers',
  'position',
  'force',
  'timeout',
  // A pause between keys, which virtual time does not need.
  'delay',
  'sourcePosition',
  'targetPosition',
];

interface ClickOptions {
  button?: 'left' | 'right' | 'middle';
  clickCount?: number;
  modifiers?: string[];
  position?: { x: number; y: number };
  force?: boolean;
  timeout?: number;
}

export class GpuiLocator implements UiLocator {
  constructor(
    readonly session: GpuiSession,
    readonly steps: readonly Step[] = [],
  ) {}

  private with(step: Step): GpuiLocator {
    return new GpuiLocator(this.session, [...this.steps, step]);
  }

  toString(): string {
    const text = this.steps.map((step) =>
      step.kind === 'css'
        ? step.selector
        : JSON.stringify(step, (_k, v: unknown) => (v instanceof RegExp ? String(v) : v)),
    );
    return `locator(${text.join(' >> ')})`;
  }

  page(): UiPage {
    return this.session.page;
  }

  // ---- finders

  locator(selector: string | UiLocator, options?: UiLocatorOptions): GpuiLocator {
    const next =
      typeof selector === 'string'
        ? this.with({ kind: 'css', selector })
        : new GpuiLocator(this.session, [
            ...this.steps,
            ...(selector as unknown as GpuiLocator).steps,
          ]);
    return options ? next.filter(options) : next;
  }

  getByTestId(id: string | RegExp): GpuiLocator {
    return this.with({ kind: 'testid', id });
  }

  getByRole(role: string, options: RoleOptions = {}): GpuiLocator {
    checkRoleOptions(options);
    return this.with({ kind: 'role', role, options });
  }

  getByText(text: string | RegExp, options?: { exact?: boolean }): GpuiLocator {
    checkOptions('getByText', options ?? {}, ['exact']);
    return this.with({ kind: 'text', text, exact: options?.exact ?? false });
  }

  getByLabel(text: string | RegExp, options?: { exact?: boolean }): GpuiLocator {
    checkOptions('getByLabel', options ?? {}, ['exact']);
    return this.with({ kind: 'label', text, exact: options?.exact ?? false });
  }

  getByPlaceholder(): GpuiLocator {
    throw new Error('getByPlaceholder: marks carry no placeholder; use a test id');
  }

  getByTitle(): GpuiLocator {
    throw new Error('getByTitle: marks carry no title; use a test id');
  }

  filter(options: UiLocatorFilter = {}): GpuiLocator {
    const inner = (value: UiLocator | undefined): Step[] | undefined =>
      value && [...(value as unknown as GpuiLocator).steps];
    const filter: Filter = {
      has: inner(options.has),
      hasNot: inner(options.hasNot),
      hasText: options.hasText,
      hasNotText: options.hasNotText,
      visible: options.visible,
    };
    return this.with({ kind: 'filter', filter });
  }

  and(other: UiLocator): GpuiLocator {
    return this.with({ kind: 'and', steps: [...(other as unknown as GpuiLocator).steps] });
  }

  or(other: UiLocator): GpuiLocator {
    return this.with({ kind: 'or', steps: [...(other as unknown as GpuiLocator).steps] });
  }

  nth(index: number): GpuiLocator {
    return this.with({ kind: 'nth', index });
  }

  first(): GpuiLocator {
    return this.nth(0);
  }

  last(): GpuiLocator {
    return this.nth(-1);
  }

  async all(): Promise<GpuiLocator[]> {
    return Array.from({ length: await this.count() }, (_, i) => this.nth(i));
  }

  // ---- resolution

  /** What matches right now. */
  matches(): Found[] {
    const doc = this.session.document();
    return resolve(doc, this.steps).map((element) => ({ doc, element, mark: doc.mark(element) }));
  }

  /** The one match, or `undefined`; two or more throw, as in Playwright. */
  single(): Found | undefined {
    const found = this.matches();
    if (found.length > 1) {
      throw new Error(`strict mode violation: ${this} resolved to ${found.length} elements`);
    }
    return found[0];
  }

  describeMiss(what: string): Error {
    return new Error(`${this}: ${what}\n${excerpt(this.session.document())}`);
  }

  /** Waits for the one match. */
  async one(timeout = ACTION_TIMEOUT): Promise<Found> {
    const { found } = await this.session.until(() => {
      const found = this.single();
      return { ok: !!found, found };
    }, timeout);
    if (!found) throw this.describeMiss('no element');
    return found;
  }

  /** Wheels the scrolling ancestors, outermost first, until the target's box is inside each. */
  private async reveal(): Promise<void> {
    for (let round = 0; round < 8; round++) {
      const found = this.single();
      if (!found) return;
      const ancestors: MarkNode[] = [];
      for (let up = found.element.parent; up; up = up.parent) {
        const mark = found.doc.mark(up as Element);
        if (mark?.scroll) ancestors.unshift(mark);
      }
      let moved = false;
      for (const view of ancestors) {
        const clip = view.clip;
        if (!clip) continue;
        const target = found.mark.box;
        const delta = (start: number, size: number, from: number, room: number): number => {
          if (start < from) return start - from;
          if (start + size > from + room) return Math.min(start - from, start + size - from - room);
          return 0;
        };
        const dx = delta(target.x, target.w, clip.x, clip.w);
        const dy = delta(target.y, target.h, clip.y, clip.h);
        if (!dx && !dy) continue;
        await this.session.wheel(clip.x + clip.w / 2, clip.y + clip.h / 2, dx, dy);
        const after = this.single()?.mark.box;
        moved = !!after && (after.x !== target.x || after.y !== target.y);
        if (moved) break;
      }
      if (!moved) return;
    }
  }

  /** The target once it can take a pointer: one, visible, enabled and on top at the point. */
  private async target(
    options: ClickOptions & { enabled?: boolean; hit?: boolean } = {},
  ): Promise<Found & { x: number; y: number }> {
    const { enabled = true, hit = true, ...pointer } = options;
    checkOptions('a pointer action', pointer, CLICK_OPTIONS);
    const { force, position } = pointer;
    let why = 'no element';
    const check = async () => {
      let found = this.single();
      if (!found) return { ok: false, why: 'no element' };
      await this.reveal();
      found = this.single();
      if (!found) return { ok: false, why: 'no element' };
      const { mark } = found;
      if (!isVisibleMark(mark)) return { ok: false, why: 'element is not visible' };
      const clip = mark.clip as NonNullable<MarkNode['clip']>;
      const x = position ? mark.box.x + position.x : clip.x + clip.w / 2;
      const y = position ? mark.box.y + position.y : clip.y + clip.h / 2;
      const at = { ...found, x, y };
      if (force) return { ok: true, why, at };
      if (enabled && mark.disabled) return { ok: false, why: 'element is not enabled' };
      if (hit) {
        const reply = await this.session.send('hit', { node: mark.n, x, y });
        const answer = reply.result as { hit: boolean; top: number | null };
        if (!answer.hit) {
          const top =
            answer.top === null ? undefined : findMark(found.doc.root, found.doc, answer.top);
          return {
            ok: false,
            why: `${top?.testid ?? 'another element'} intercepts pointer events (covered)`,
          };
        }
      }
      return { ok: true, why, at };
    };
    const result = await this.session.until(check, options.timeout ?? ACTION_TIMEOUT);
    why = result.why;
    if (!result.ok || !('at' in result) || !result.at) throw this.describeMiss(why);
    return result.at;
  }

  // ---- actions

  async click(options: ClickOptions = {}): Promise<void> {
    if (this.session.blank) return;
    const { x, y } = await this.target(options);
    await this.session.page.mouse.press(x, y, options);
  }

  dblclick(options: ClickOptions = {}): Promise<void> {
    return this.click({ ...options, clickCount: 2 });
  }

  async hover(options: ClickOptions = {}): Promise<void> {
    if (this.session.blank) return;
    const { x, y } = await this.target({ ...options, enabled: false });
    await this.session.page.mouse.move(x, y);
  }

  /** The host focuses the first mark in the element that tracks a handle; with none, a click. */
  async focus(options: ClickOptions = {}): Promise<void> {
    if (this.session.blank) return;
    const found = await this.one(options.timeout);
    if (found.mark.focused) return;
    const [own, ...inside] = marksIn(found.doc, found.element);
    const take = async (n: number) =>
      ((await this.session.input('focus', { node: n })).result as { focused: boolean }).focused;
    // As `element.focus()`: the element itself takes it from a descendant. A wrapper that cannot
    // keeps one that already has it.
    if (await take(own as number)) return;
    if (hasFocus(found.doc, found.element)) return;
    for (const n of inside) if (await take(n)) return;
    await this.click(options);
  }

  /** As in a browser, nothing happens unless the focus is in the element. */
  async blur(): Promise<void> {
    if (this.session.blank) return;
    const found = await this.one(undefined);
    if (hasFocus(found.doc, found.element)) await this.session.input('blur', {});
  }

  private async editable(options: ClickOptions): Promise<void> {
    const found = await this.target(options);
    const { mark } = found;
    const textual = /^(textbox|searchbox|combobox|textarea|textinput|spinbutton)$/i;
    if (mark.value === undefined && !textual.test(mark.role ?? '')) {
      throw new Error(`${this} is not a text input`);
    }
    await this.session.page.mouse.press(found.x, found.y, {});
  }

  async fill(value: string, options: ClickOptions = {}): Promise<void> {
    if (this.session.blank) return;
    await this.editable(options);
    await this.session.input('key', { key: 'secondary-a' });
    if (value === '') await this.session.input('key', { key: 'backspace' });
    else await this.session.input('text', { text: value, whole: true });
  }

  clear(options: ClickOptions = {}): Promise<void> {
    return this.fill('', options);
  }

  async selectText(options: ClickOptions = {}): Promise<void> {
    if (this.session.blank) return;
    await this.editable(options);
    await this.session.input('key', { key: 'secondary-a' });
  }

  async press(key: string, options: ClickOptions = {}): Promise<void> {
    if (this.session.blank) return;
    await this.focus(options);
    await this.session.page.keyboard.press(key);
  }

  async type(text: string, options: ClickOptions = {}): Promise<void> {
    if (this.session.blank) return;
    await this.focus(options);
    await this.session.input('text', { text });
  }

  pressSequentially(text: string, options: ClickOptions = {}): Promise<void> {
    return this.type(text, options);
  }

  private async setChecked(wanted: boolean, options: ClickOptions): Promise<void> {
    if (this.session.blank) return;
    if (((await this.one(options.timeout)).mark.checked === 'true') === wanted) return;
    await this.click(options);
    if (((await this.one()).mark.checked === 'true') !== wanted) {
      throw this.describeMiss('clicking did not change its checked state');
    }
  }

  check(options: ClickOptions = {}): Promise<void> {
    return this.setChecked(true, options);
  }

  uncheck(options: ClickOptions = {}): Promise<void> {
    return this.setChecked(false, options);
  }

  /** Opens the list and clicks the row carrying the value or the label. */
  async selectOption(
    values: Opts<Locator['selectOption']>,
    options?: Opts<Locator['selectOption'], 1>,
  ): Promise<string[]> {
    if (this.session.blank) return [];
    const [wanted, ...more] = Array.isArray(values) ? values : [values];
    if (typeof wanted !== 'string' || more.length > 0)
      throw new Error('selectOption: GPUI takes one value or label');
    await this.click(options);
    const quoted = JSON.stringify(wanted);
    const row = '[data-testid="select-row"]';
    await this.session.page
      .locator(`${row}[data-value=${quoted}], ${row}[data-label=${quoted}]`)
      .click(options);
    return [wanted];
  }

  async dragTo(
    target: UiLocator,
    options: ClickOptions & {
      sourcePosition?: ClickOptions['position'];
      targetPosition?: ClickOptions['position'];
    } = {},
  ): Promise<void> {
    if (this.session.blank) return;
    const from = await this.target({ ...options, position: options.sourcePosition });
    const mouse = this.session.page.mouse;
    await mouse.move(from.x, from.y);
    await mouse.down();
    const to = await (target as unknown as GpuiLocator).target({
      ...options,
      position: options.targetPosition,
      hit: false,
    });
    await mouse.move(to.x, to.y, { steps: 10 });
    await mouse.up();
  }

  async scrollIntoViewIfNeeded(options: ClickOptions = {}): Promise<void> {
    if (this.session.blank) return;
    await this.one(options.timeout);
    await this.reveal();
  }

  async scrollTo(to: { left?: number; top?: number }): Promise<void> {
    if (this.session.blank) return;
    const { mark } = await this.one();
    if (!mark.scroll || !mark.clip) throw this.describeMiss('cannot be scrolled');
    await this.session.wheel(
      mark.clip.x + mark.clip.w / 2,
      mark.clip.y + mark.clip.h / 2,
      to.left === undefined ? 0 : to.left - mark.scroll.left,
      to.top === undefined ? 0 : to.top - mark.scroll.top,
    );
  }

  async waitFor(
    options: { state?: 'attached' | 'detached' | 'visible' | 'hidden'; timeout?: number } = {},
  ): Promise<void> {
    if (this.session.blank) return;
    const state = options.state ?? 'visible';
    const { ok, shown } = await this.session.until(() => {
      const found = this.single();
      const shown: Visibility = found ? visibilityOf(found.mark) : 'hidden';
      const holds = {
        attached: !!found,
        detached: !found,
        visible: shown === 'visible',
        hidden: shown === 'hidden',
      }[state];
      return { ok: holds, shown };
    }, options.timeout ?? ACTION_TIMEOUT);
    if (ok) return;
    const why = shown === 'clipped' ? `: ${CLIPPED}` : '';
    throw this.describeMiss(`did not become ${state}${why}`);
  }

  // ---- reads

  async count(): Promise<number> {
    await this.session.pump();
    return this.matches().length;
  }

  private async read<T>(timeout: number | undefined, get: (mark: MarkNode) => T): Promise<T> {
    return get((await this.one(timeout)).mark);
  }

  innerText(options?: { timeout?: number }): Promise<string> {
    return this.read(options?.timeout, innerText);
  }

  textContent(options?: { timeout?: number }): Promise<string | null> {
    return this.read(options?.timeout, textContent);
  }

  async allInnerTexts(): Promise<string[]> {
    await this.session.pump();
    return this.matches().map((found) => innerText(found.mark));
  }

  async allTextContents(): Promise<string[]> {
    await this.session.pump();
    return this.matches().map((found) => textContent(found.mark));
  }

  inputValue(options?: { timeout?: number }): Promise<string> {
    return this.read(options?.timeout, (mark) => {
      if (mark.value === undefined) throw new Error(`${this} has no value: not an input`);
      return mark.value;
    });
  }

  async getAttribute(name: string, options?: { timeout?: number }): Promise<string | null> {
    // A mark's id is its test id, which is what `aria-describedby` names here.
    if (name === 'id') return (await this.one(options?.timeout)).element.attribs['data-testid'];
    if (!isMarkAttribute(name)) throw new Error(`no mark has the attribute "${name}"`);
    const found = await this.one(options?.timeout);
    return found.element.attribs[name] ?? null;
  }

  async boundingBox(options?: { timeout?: number }): Promise<UiBox | null> {
    const { mark } = await this.one(options?.timeout);
    return mark.box.w > 0 || mark.box.h > 0 ? uiBox(mark) : null;
  }

  /** A clipped element is neither, so both reads throw on one rather than answer. */
  private async shown(): Promise<Visibility> {
    await this.session.pump();
    const found = this.single();
    const shown = found ? visibilityOf(found.mark) : 'hidden';
    if (shown === 'clipped') throw this.describeMiss(CLIPPED);
    return shown;
  }

  async isVisible(): Promise<boolean> {
    return (await this.shown()) === 'visible';
  }

  async isHidden(): Promise<boolean> {
    return (await this.shown()) === 'hidden';
  }

  isDisabled(options?: { timeout?: number }): Promise<boolean> {
    return this.read(options?.timeout, (mark) => !!mark.disabled);
  }

  async isEnabled(options?: { timeout?: number }): Promise<boolean> {
    return !(await this.isDisabled(options));
  }

  isChecked(options?: { timeout?: number }): Promise<boolean> {
    return this.read(options?.timeout, (mark) => mark.checked === 'true');
  }
}

function hasFocus(doc: Doc, element: Element): boolean {
  return !!doc.mark(element).focused || elementsOf(element).some((child) => hasFocus(doc, child));
}

/** Tree numbers of the element's mark and those under it, outermost first. */
function marksIn(doc: Doc, element: Element): number[] {
  const own = doc.mark(element).n;
  return [own, ...elementsOf(element).flatMap((child) => marksIn(doc, child))];
}

function findMark(element: Element, doc: Doc, n: number): MarkNode | undefined {
  const mark = doc.mark(element);
  if (mark.n === n) return mark;
  for (const child of elementsOf(element)) {
    const found = findMark(child, doc, n);
    if (found) return found;
  }
  return undefined;
}

class GpuiMouse {
  private at = { x: 0, y: 0 };

  constructor(
    private readonly session: GpuiSession,
    private readonly held: ReadonlySet<string>,
  ) {}

  private send(type: 'move' | 'down' | 'up', options: ClickOptions = {}): Promise<Reply> {
    return this.session.send('mouse', {
      type,
      ...this.at,
      button: options.button ?? 'left',
      clicks: options.clickCount ?? 1,
      modifiers: pointerModifiers(
        [...this.held, ...(options.modifiers ?? [])],
        this.session.secondary,
      ),
    });
  }

  /** A whole click at a point, then the app comes to rest. */
  async press(x: number, y: number, options: ClickOptions): Promise<void> {
    await this.session.pump();
    this.at = { x, y };
    await this.send('move', options);
    for (let click = 1; click <= (options.clickCount ?? 1); click++) {
      await this.send('down', { ...options, clickCount: click });
      await this.send('up', { ...options, clickCount: click });
    }
    await this.session.pump();
  }

  async move(x: number, y: number, options: { steps?: number } = {}): Promise<void> {
    await this.session.pump();
    const from = this.at;
    const steps = options.steps ?? 1;
    for (let i = 1; i <= steps; i++) {
      this.at = { x: from.x + ((x - from.x) * i) / steps, y: from.y + ((y - from.y) * i) / steps };
      await this.send('move');
    }
    await this.session.pump();
  }

  async down(options?: ClickOptions): Promise<void> {
    await this.send('down', options);
    await this.session.pump();
  }

  async up(options?: ClickOptions): Promise<void> {
    await this.send('up', options);
    await this.session.pump();
  }

  click(x: number, y: number, options: ClickOptions = {}): Promise<void> {
    return this.press(x, y, options);
  }

  dblclick(x: number, y: number, options: ClickOptions = {}): Promise<void> {
    return this.press(x, y, { ...options, clickCount: 2 });
  }

  async wheel(dx: number, dy: number): Promise<void> {
    await this.session.input('wheel', {
      ...this.at,
      dx,
      dy,
      modifiers: pointerModifiers(this.held, this.session.secondary),
    });
  }
}

class GpuiKeyboard {
  constructor(
    private readonly session: GpuiSession,
    private readonly held: Set<string>,
  ) {}

  async press(key: string): Promise<void> {
    await this.session.input('key', { key: chordOf(key, this.session.secondary, this.held) });
  }

  async type(text: string): Promise<void> {
    await this.session.input('text', { text });
  }

  async insertText(text: string): Promise<void> {
    await this.session.input('text', { text, whole: true });
  }

  async down(key: string): Promise<void> {
    if (key in MODIFIERS) this.held.add(key);
    else await this.half(key, 'down');
  }

  async up(key: string): Promise<void> {
    if (key in MODIFIERS) this.held.delete(key);
    else await this.half(key, 'up');
  }

  private async half(key: string, phase: 'down' | 'up'): Promise<void> {
    await this.session.input('key', {
      key: chordOf(key, this.session.secondary, this.held),
      phase,
    });
  }
}

const parseTicks = (ticks: number | string): number => {
  if (typeof ticks === 'number') return ticks;
  return ticks.split(':').reduce((total, part) => total * 60 + Number(part), 0) * 1000;
};

export class GpuiPage implements UiPage {
  readonly mouse: GpuiMouse;
  readonly keyboard: GpuiKeyboard;
  private readonly root: GpuiLocator;

  constructor(private readonly session: GpuiSession) {
    this.root = new GpuiLocator(session);
    const held = new Set<string>();
    this.mouse = new GpuiMouse(session, held);
    this.keyboard = new GpuiKeyboard(session, held);
  }

  readonly clock = {
    install: async (options?: { time?: number | string | Date }): Promise<void> => {
      if (options?.time === undefined) return;
      if (Math.abs(new Date(options.time).getTime() - this.session.wallTime) > 1000) {
        throw new Error('clock.install with a new time: pass clockTime to relaunch() on GPUI');
      }
    },
    runFor: (ticks: number | string): Promise<void> => this.session.advance(parseTicks(ticks)),
    fastForward: (ticks: number | string): Promise<void> => this.session.advance(parseTicks(ticks)),
    pauseAt: async (time: number | string | Date): Promise<void> => {
      const delta = new Date(time).getTime() - this.session.wallTime;
      if (delta < 0) throw new Error('clock.pauseAt: the virtual clock does not go back');
      await this.session.advance(delta);
    },
    resume: async (): Promise<void> => {},
    setFixedTime: async (): Promise<void> => {
      throw new Error('clock.setFixedTime has no meaning on GPUI');
    },
    setSystemTime: async (): Promise<void> => {
      throw new Error('clock.setSystemTime has no meaning on GPUI');
    },
  };

  locator(selector: string | UiLocator, options?: UiLocatorOptions): GpuiLocator {
    return this.root.locator(selector, options);
  }

  getByTestId(id: string | RegExp): GpuiLocator {
    return this.root.getByTestId(id);
  }

  getByRole(role: string, options?: RoleOptions): GpuiLocator {
    return this.root.getByRole(role, options);
  }

  getByText(text: string | RegExp, options?: { exact?: boolean }): GpuiLocator {
    return this.root.getByText(text, options);
  }

  getByLabel(text: string | RegExp, options?: { exact?: boolean }): GpuiLocator {
    return this.root.getByLabel(text, options);
  }

  getByPlaceholder(): GpuiLocator {
    return this.root.getByPlaceholder();
  }

  getByTitle(): GpuiLocator {
    return this.root.getByTitle();
  }

  click(selector: string, options?: ClickOptions): Promise<void> {
    return this.locator(selector).click(options);
  }

  fill(selector: string, value: string, options?: ClickOptions): Promise<void> {
    return this.locator(selector).fill(value, options);
  }

  press(selector: string, key: string, options?: ClickOptions): Promise<void> {
    return this.locator(selector).press(key, options);
  }

  selectOption(selector: string, values: Opts<Page['selectOption'], 1>): Promise<string[]> {
    return this.locator(selector).selectOption(values);
  }

  async waitForSelector(
    selector: string,
    options?: Parameters<GpuiLocator['waitFor']>[0],
  ): Promise<null> {
    await this.locator(selector).first().waitFor(options);
    return null;
  }

  async goto(url: string): Promise<null> {
    await this.session.reopen(new URL(url).searchParams.get('window') ?? undefined);
    return null;
  }

  async reload(): Promise<null> {
    await this.session.reopen();
    return null;
  }

  async setViewportSize(size: UiSize): Promise<void> {
    this.session.windowSize = size;
    await this.session.input('resize', { ...size });
  }

  viewportSize(): UiSize | null {
    return this.session.windowSize;
  }

  /** Reduced motion always holds on GPUI. */
  async emulateMedia(): Promise<void> {}

  on(event: string, listener: (value: never) => unknown): this {
    this.session.listen(event, listener);
    return this;
  }
}
