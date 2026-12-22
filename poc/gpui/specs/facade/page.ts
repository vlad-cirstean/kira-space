// A thin Playwright-shaped adapter over `../driver.ts`. CSS selectors and `evaluate` closures run
// against a read-only element tree built from the grid's marks, with the web grid's class names and
// test ids. Anything not implemented throws its name.

import { type App, launch, type NodeInfo } from '../driver';

// Hoisted transitive dependencies; the spike adds none of its own.
const MODULES = '../../../../node_modules/.bun/node_modules';
const { selectAll, selectOne } = require(`${MODULES}/css-select`);
const { Element: DomElement } = require(`${MODULES}/domhandler`);

const WAIT_MS = 15_000;
const POLL_MS = 50;
const sleep = (ms: number) => new Promise<void>((done) => setTimeout(done, ms));

interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}

interface Scroll {
  scrollLeft: number;
  scrollTop: number;
  clientWidth: number;
  clientHeight: number;
  scrollWidth: number;
  scrollHeight: number;
}

interface DomNode {
  attribs: Record<string, string>;
  children: DomNode[];
  parent: DomNode | null;
  rect: Rect;
  scroll?: Scroll;
  markId?: string;
}

const union = (rects: Rect[]): Rect => {
  if (rects.length === 0) return { x: 0, y: 0, width: 0, height: 0 };
  const x = Math.min(...rects.map((r) => r.x));
  const y = Math.min(...rects.map((r) => r.y));
  return {
    x,
    y,
    width: Math.max(...rects.map((r) => r.x + r.width)) - x,
    height: Math.max(...rects.map((r) => r.y + r.height)) - y,
  };
};

const element = (
  attribs: Record<string, string>,
  children: DomNode[] = [],
  extra: Partial<DomNode> & { rect?: Rect } = {},
): DomNode => {
  const node = new DomElement('div', attribs, children) as DomNode;
  for (const child of children) child.parent = node;
  return Object.assign(node, { rect: union(children.map((c) => c.rect)), ...extra });
};

const rectOf = (n: NodeInfo): Rect => ({ x: n.x, y: n.y, width: n.w, height: n.h });

const unsupported = <T extends object>(target: T, what: string): T =>
  new Proxy(target, {
    get(object, name, receiver) {
      // `then` is probed by `await`.
      if (typeof name === 'string' && name !== 'then' && !(name in object)) {
        throw new Error(`unsupported ${what} member: ${name}`);
      }
      return Reflect.get(object, name, receiver);
    },
    // The element tree is read-only; a page keeps its own fields.
    set(object, name, value, receiver) {
      if (what === 'element' || !(name in object)) {
        throw new Error(`unsupported ${what} write: ${String(name)}`);
      }
      return Reflect.set(object, name, value, receiver);
    },
  });

export class ShimElement {
  static wrap(node: DomNode): ShimElement {
    const shim = new ShimElement(node);
    return unsupported(shim, 'element');
  }

  constructor(readonly node: DomNode) {}

  querySelector(selector: string): ShimElement | null {
    const found = selectOne(selector, this.node.children) as DomNode | null;
    return found ? ShimElement.wrap(found) : null;
  }

  getBoundingClientRect() {
    const { x, y, width, height } = this.node.rect;
    return { x, y, width, height, left: x, top: y, right: x + width, bottom: y + height };
  }

  private scrolling(): Scroll {
    if (!this.node.scroll) throw new Error('unsupported element member: scroll sizes');
    return this.node.scroll;
  }

  get scrollLeft() {
    return this.scrolling().scrollLeft;
  }
  get scrollTop() {
    return this.scrolling().scrollTop;
  }
  get clientWidth() {
    return this.scrolling().clientWidth;
  }
  get clientHeight() {
    return this.scrolling().clientHeight;
  }
  get scrollWidth() {
    return this.scrolling().scrollWidth;
  }
  get scrollHeight() {
    return this.scrolling().scrollHeight;
  }
}

// The web grid's tree: data grid, header cells, viewport, canvas, rows, cells.
const tree = (nodes: NodeInfo[]): DomNode => {
  const rows = new Map<string, DomNode[]>();
  const headers: DomNode[] = [];
  let viewport: NodeInfo | undefined;
  for (const n of nodes) {
    if (n.id === 'grid-viewport') viewport = n;
    if (n.id.endsWith('/text') || n.id.endsWith('/badge')) continue;
    const [kind, first, ...rest] = n.id.split(':');
    const extra = { rect: rectOf(n), markId: n.id };
    if (kind === 'grid-header') {
      const column = [first, ...rest].join(':');
      headers.push(
        element({ 'data-testid': 'grid-header-cell', 'data-column': column }, [], extra),
      );
    } else if (kind === 'grid-gutter') {
      const cell = element(
        { 'data-testid': 'grid-gutter-cell', class: 'slick-cell kira-gutter' },
        [],
        extra,
      );
      rows.set(first, [cell, ...(rows.get(first) ?? [])]);
    } else if (kind === 'grid-cell') {
      const classes = ['slick-cell'];
      if (n.selected) classes.push('kira-cell-selected');
      if (n.attrs.active === 'true') classes.push('active');
      const cell = element(
        { 'data-testid': 'grid-cell', 'data-column': rest.join(':'), class: classes.join(' ') },
        [],
        extra,
      );
      rows.set(first, [...(rows.get(first) ?? []), cell]);
    }
  }
  if (!viewport) throw new Error('no grid-viewport mark');
  const value = (name: string) => Number(viewport.attrs[name]);
  const rowNodes = [...rows].map(([row, cells]) =>
    element({ 'data-testid': 'grid-row', 'data-row': row, class: 'slick-row' }, cells),
  );
  const rect = { x: value('x'), y: value('y'), width: value('width'), height: value('height') };
  const body = element({ class: 'slick-viewport' }, [element({ class: 'grid-canvas' }, rowNodes)], {
    rect,
    scroll: {
      scrollLeft: value('scrollLeft'),
      scrollTop: value('scrollTop'),
      clientWidth: rect.width,
      clientHeight: rect.height,
      scrollWidth: value('scrollWidth'),
      scrollHeight: value('scrollHeight'),
    },
  });
  return element({}, [element({ 'data-testid': 'data-grid' }, [...headers, body])]);
};

class FacadeLocator {
  constructor(
    private readonly page: FacadePage,
    private readonly selector: string,
  ) {}

  // Strict and waiting, as Playwright's locator.
  private async one(): Promise<DomNode> {
    const end = Date.now() + WAIT_MS;
    for (;;) {
      const root = tree(await this.page.app.nodes(''));
      const found = selectAll(this.selector, root.children) as DomNode[];
      if (found.length === 1) return found[0];
      if (found.length > 1) throw new Error(`${this.selector}: ${found.length} elements`);
      if (Date.now() > end) throw new Error(`${this.selector} not found`);
      await sleep(POLL_MS);
    }
  }

  async boundingBox(): Promise<Rect> {
    return (await this.one()).rect;
  }

  async click(): Promise<void> {
    const { markId } = await this.one();
    if (!markId) throw new Error(`${this.selector} is not a marked element`);
    await this.page.app.node(markId).click();
  }

  async evaluate<R>(closure: (el: ShimElement) => R): Promise<R> {
    const el = ShimElement.wrap(await this.one());
    // Closures reach `Element.prototype` for a box; Node has no DOM.
    const scope = globalThis as { Element?: unknown };
    const before = scope.Element;
    scope.Element = ShimElement;
    try {
      return await closure(el);
    } finally {
      scope.Element = before;
    }
  }
}

const KEYS: Record<string, string> = {
  ArrowLeft: 'left',
  ArrowRight: 'right',
  ArrowUp: 'up',
  ArrowDown: 'down',
};

export class FacadePage {
  private launched: App | null = null;
  private pointer = { x: 0, y: 0 };

  constructor() {
    // biome-ignore lint/correctness/noConstructorReturn: unknown page members must throw by name.
    return unsupported(this, 'page');
  }

  get app(): App {
    if (!this.launched) throw new Error('the grid is not open');
    return this.launched;
  }

  async open(example: string, args: string[]): Promise<void> {
    this.launched = await launch(example, args);
  }

  async close(): Promise<void> {
    await this.launched?.close();
  }

  locator(selector: string): FacadeLocator {
    return unsupported(new FacadeLocator(this, selector), 'locator');
  }

  readonly keyboard = {
    press: async (key: string): Promise<void> => {
      const chord = KEYS[key];
      if (!chord) throw new Error(`unsupported key: ${key}`);
      await this.app.press(chord);
      await this.app.frame();
    },
  };

  readonly mouse = {
    move: async (x: number, y: number): Promise<void> => {
      this.pointer = { x, y };
      await this.app.mouse('move', x, y);
    },
    wheel: async (dx: number, dy: number): Promise<void> => {
      await this.app.wheel(this.pointer.x, this.pointer.y, dx, dy);
      await this.app.frame();
    },
  };
}
