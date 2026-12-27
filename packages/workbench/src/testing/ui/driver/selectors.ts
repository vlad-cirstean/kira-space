/** The host's mark tree as a document for `css-select`, plus Playwright's locator steps over it.
 * A selector a mark can never match (class, tag, id, an attribute no mark has) throws: it would
 * otherwise pass every negated assertion. */
import { selectAll } from 'css-select';
import { Element, Text } from 'domhandler';
import type { MarkNode, TextNode } from './host.ts';
import { compoundsOf, splitTopLevel } from './selectorSyntax.ts';

export interface Doc {
  root: Element;
  mark(element: Element): MarkNode;
  /** Position in document order. */
  order(element: Element): number;
}

const isText = (node: MarkNode | TextNode): node is TextNode => 'text' in node;

/** What the element has no accessor for, a view records as `data-<name without aria->`. */
const DATA_ATTRIBUTES = [
  'tabindex',
  'aria-posinset',
  'aria-setsize',
  'aria-valuenow',
  'aria-valuemin',
  'aria-valuemax',
  'aria-haspopup',
  'aria-describedby',
];

const attribsOf = (node: MarkNode): Record<string, string> => {
  const attribs: Record<string, string> = { ...node.attrs };
  if (node.testid !== undefined) attribs['data-testid'] = node.testid;
  if (node.role !== undefined) attribs.role = node.role;
  if (node.label !== undefined) attribs['aria-label'] = node.label;
  // An `optgroup` states its name in `label`.
  if (node.role === 'group' && node.label !== undefined) attribs.label = node.label;
  if (node.value !== undefined) attribs.value = node.value;
  if (node.placeholder !== undefined) attribs.placeholder = node.placeholder;
  if (node.attrs?.['data-readonly'] === 'true') attribs.readonly = '';
  if (node.attrs?.['data-invalid'] === 'true') attribs['aria-invalid'] = 'true';
  const current = node.attrs?.['data-current'];
  if (current === 'true' || current === 'step') attribs['aria-current'] = current;
  if (node.attrs?.['data-busy'] === 'true') attribs['aria-busy'] = 'true';
  if (node.attrs?.['data-href']) attribs.href = node.attrs['data-href'];
  // Only an input's kind is the web's `type`; other marks use `data-type` for their own values.
  const type = node.attrs?.['data-type'];
  if (type === 'password' || type === 'text') attribs.type = type;
  if (node.attrs?.['data-inert'] !== undefined) attribs.inert = '';
  const keys = node.attrs?.['data-keyshortcuts'];
  if (keys) attribs['aria-keyshortcuts'] = keys;
  const active = node.attrs?.['data-activedescendant'];
  if (active) attribs['aria-activedescendant'] = active;
  for (const name of DATA_ATTRIBUTES) {
    const value = node.attrs?.[`data-${name.replace('aria-', '')}`];
    if (value) attribs[name] = value;
  }
  if (node.selected !== undefined) attribs['aria-selected'] = String(node.selected);
  if (node.expanded !== undefined) attribs['aria-expanded'] = String(node.expanded);
  if (node.level !== undefined) attribs['aria-level'] = String(node.level);
  // The note editor is the one editable document.
  if (node.testid === 'rich-editor') attribs.contenteditable = 'true';
  // A toggled button is `aria-pressed` on the web; checkbox, switch and radio are `aria-checked`.
  if (node.checked !== undefined) {
    attribs[node.role === 'button' ? 'aria-pressed' : 'aria-checked'] = node.checked;
  }
  if (node.disabled) {
    attribs.disabled = '';
    attribs['aria-disabled'] = 'true';
  }
  return attribs;
};

const ATTRIBUTES = new Set([
  'role',
  'value',
  'placeholder',
  'readonly',
  'type',
  'aria-invalid',
  'aria-current',
  'aria-busy',
  'href',
  'aria-keyshortcuts',
  'disabled',
  'label',
  'inert',
  'aria-label',
  'aria-selected',
  'aria-expanded',
  'aria-level',
  'aria-checked',
  'aria-pressed',
  'aria-disabled',
  'aria-activedescendant',
  'contenteditable',
  ...DATA_ATTRIBUTES,
]);

/** True for an attribute a mark can carry: a `data-*` value, or one read from the drawn element.
 * `data-state` is web library state and no mark has it. */
export const isMarkAttribute = (name: string): boolean =>
  (name.startsWith('data-') && name !== 'data-state') || ATTRIBUTES.has(name);

export function documentOf(tree: MarkNode): Doc {
  const marks = new WeakMap<Element, MarkNode>();
  const positions = new WeakMap<Element, number>();
  let next = 0;
  const build = (node: MarkNode): Element => {
    const element = new Element('mark', attribsOf(node));
    marks.set(element, node);
    positions.set(element, next++);
    const children = (node.children ?? [])
      .filter((child) => !isText(child) || !(child.echo || child.field))
      .map((child) => (isText(child) ? new Text(child.text) : build(child)));
    for (let i = 0; i < children.length; i++) {
      children[i].parent = element;
      children[i].prev = children[i - 1] ?? null;
      children[i].next = children[i + 1] ?? null;
    }
    element.children = children;
    return element;
  };
  const root = build(tree);
  return {
    root,
    mark: (element) => marks.get(element) as MarkNode,
    order: (element) => positions.get(element) ?? 0,
  };
}

export const elementsOf = (element: Element): Element[] =>
  element.children.filter((child): child is Element => child instanceof Element);

function textNodes(node: MarkNode, into: TextNode[], own: boolean): TextNode[] {
  for (const child of node.children ?? []) {
    if (!isText(child)) textNodes(child, into, false);
    else if (!child.field && (own || !child.echo)) into.push(child);
  }
  return into;
}

export const textsOf = (node: MarkNode): TextNode[] => textNodes(node, [], true);

export const textContent = (node: MarkNode): string =>
  textsOf(node)
    .map((text) => text.text)
    .join('');

/** Pieces on the same line join directly, as inline boxes do; a new line starts a new one. */
export function innerText(node: MarkNode): string {
  let out = '';
  let last: TextNode | undefined;
  for (const piece of textsOf(node)) {
    if (last && piece.box.y >= last.box.y + last.box.h) out += '\n';
    out += piece.text;
    last = piece;
  }
  return out;
}

export const normalize = (text: string): string =>
  text
    .replace(/\u200b/g, '')
    .replace(/\s+/g, ' ')
    .trim();

function textMatches(actual: string, wanted: string | RegExp, exact = false): boolean {
  if (wanted instanceof RegExp) {
    wanted.lastIndex = 0;
    return wanted.test(normalize(actual));
  }
  const a = normalize(actual);
  const w = normalize(wanted);
  return exact ? a === w : a.toLowerCase().includes(w.toLowerCase());
}

/** `clipped`: laid out, but no part of it inside its content mask. Neither visible nor hidden. */
export type Visibility = 'visible' | 'hidden' | 'clipped';

/** A non-empty box: what `:visible` and `visible: true` keep, as a browser does. */
const isLaidOut = (node: MarkNode): boolean => !node.hidden && node.box.w > 0 && node.box.h > 0;

export function visibilityOf(node: MarkNode): Visibility {
  if (!isLaidOut(node)) return 'hidden';
  return node.clip && node.clip.w > 0 && node.clip.h > 0 ? 'visible' : 'clipped';
}

export const isVisibleMark = (node: MarkNode): boolean => visibilityOf(node) === 'visible';

const unsupported = (selector: string, what: string): Error =>
  new Error(`selector ${JSON.stringify(selector)}: ${what} has no meaning on GPUI marks`);

function checkSelector(selector: string): void {
  for (const { tags, attributes } of compoundsOf(selector)) {
    if (tags.length > 0) throw unsupported(selector, 'a tag name');
    const ids = new Set<string>();
    for (const attribute of attributes) {
      if (attribute.form !== 'attribute') throw unsupported(selector, 'a class or id');
      if (!isMarkAttribute(attribute.name)) {
        throw unsupported(selector, `attribute [${attribute.name}]`);
      }
      if (attribute.name === 'data-testid' && attribute.exact) ids.add(attribute.value);
    }
    if (ids.size > 1) {
      throw unsupported(selector, `one element with the test ids ${[...ids].join(' and ')}`);
    }
  }
}

export interface Filter {
  has?: Step[];
  hasNot?: Step[];
  hasText?: string | RegExp;
  hasNotText?: string | RegExp;
  visible?: boolean;
}

export interface RoleOptions {
  name?: string | RegExp;
  exact?: boolean;
  checked?: boolean;
  disabled?: boolean;
  expanded?: boolean;
  selected?: boolean;
  level?: number;
  /** Every laid-out mark is in the tree here, so it changes nothing. */
  includeHidden?: boolean;
}

const ROLE_OPTIONS = [
  'name',
  'exact',
  'checked',
  'disabled',
  'expanded',
  'selected',
  'level',
  'includeHidden',
];

/** An option the driver does not read would let a wrong element satisfy the claim. */
export function checkOptions(what: string, options: object, known: readonly string[]): void {
  const unknown = Object.entries(options).find(
    ([name, value]) => value !== undefined && !known.includes(name),
  );
  if (unknown) throw new Error(`${what}: the option "${unknown[0]}" has no meaning on GPUI`);
}

export const checkRoleOptions = (options: RoleOptions): void =>
  checkOptions('getByRole', options, ROLE_OPTIONS);

export type Step =
  | { kind: 'css'; selector: string }
  | { kind: 'testid'; id: string | RegExp }
  | { kind: 'role'; role: string; options: RoleOptions }
  | { kind: 'text'; text: string | RegExp; exact: boolean }
  | { kind: 'label'; text: string | RegExp; exact: boolean }
  | { kind: 'filter'; filter: Filter }
  | { kind: 'and'; steps: Step[] }
  | { kind: 'or'; steps: Step[] }
  | { kind: 'nth'; index: number };

const descendants = (scope: Element): Element[] => {
  const out: Element[] = [];
  const walk = (element: Element): void => {
    for (const child of elementsOf(element)) {
      out.push(child);
      walk(child);
    }
  };
  walk(scope);
  return out;
};

const roleName = (role: string): string => role.toLowerCase().replace(/[-_\s]/g, '');

function hasRole(doc: Doc, element: Element, role: string, options: RoleOptions): boolean {
  const mark = doc.mark(element);
  if (roleName(mark.role ?? '') !== roleName(role)) return false;
  if (options.name !== undefined) {
    const name = mark.label ?? textContent(mark);
    if (!textMatches(name, options.name, options.exact)) return false;
  }
  // A mark with no such state is neither: `expanded: false` asks for one that is collapsed.
  if (options.checked !== undefined) {
    if (mark.checked === undefined || (mark.checked === 'true') !== options.checked) return false;
  }
  if (options.disabled !== undefined && !!mark.disabled !== options.disabled) return false;
  if (options.expanded !== undefined && mark.expanded !== options.expanded) return false;
  if (options.selected !== undefined && mark.selected !== options.selected) return false;
  return options.level === undefined || mark.level === options.level;
}

function css(doc: Doc, scopes: Element[], selector: string): Element[] {
  const chain = splitTopLevel(selector, '>>');
  if (chain.length > 1) {
    return chain.reduce((from, part) => css(doc, from, part), scopes);
  }
  if (selector.startsWith('nth=')) {
    const index = Number(selector.slice(4));
    const found = scopes.at(index);
    return found ? [found] : [];
  }
  if (selector.startsWith('visible=')) {
    const wanted = selector.slice(8) === 'true';
    return scopes.filter((element) => isLaidOut(doc.mark(element)) === wanted);
  }
  if (/^(xpath=|\/\/|\.\.|text=|role=|internal:)/.test(selector)) {
    throw unsupported(selector, 'this selector engine');
  }
  checkSelector(selector);
  return scopes.flatMap((scope) =>
    selectAll<Element, Element>(selector, elementsOf(scope), {
      context: scope,
      pseudos: {
        // The parser keeps the quotes of a pseudo class it does not know.
        'has-text': (element, wanted) =>
          textMatches(
            textContent(doc.mark(element as Element)),
            (wanted ?? '').replace(/^(["'])(.*)\1$/, '$2'),
          ),
        visible: (element) => isLaidOut(doc.mark(element as Element)),
      },
    }),
  );
}

function keep(doc: Doc, element: Element, filter: Filter): boolean {
  const mark = doc.mark(element);
  const within = (steps: Step[]): boolean => resolve(doc, steps, [element]).length > 0;
  if (filter.has && !within(filter.has)) return false;
  if (filter.hasNot && within(filter.hasNot)) return false;
  if (filter.hasText !== undefined && !textMatches(textContent(mark), filter.hasText)) return false;
  if (filter.hasNotText !== undefined && textMatches(textContent(mark), filter.hasNotText)) {
    return false;
  }
  return filter.visible === undefined || isLaidOut(mark) === filter.visible;
}

function apply(doc: Doc, found: Element[], step: Step, scopes: Element[]): Element[] {
  switch (step.kind) {
    case 'css':
      // The page itself: a query looks below its scopes, which the root is never below.
      return step.selector === ':root' ? [doc.root] : css(doc, found, step.selector);
    case 'testid':
      return found.flatMap(descendants).filter((element) => {
        const id = element.attribs['data-testid'];
        if (id === undefined) return false;
        return step.id instanceof RegExp ? step.id.test(id) : id === step.id;
      });
    case 'role':
      return found.flatMap(descendants).filter((e) => hasRole(doc, e, step.role, step.options));
    case 'label':
      return found.flatMap(descendants).filter((element) => {
        const label = doc.mark(element).label;
        return label !== undefined && textMatches(label, step.text, step.exact);
      });
    case 'text': {
      const matches = (element: Element): boolean =>
        textMatches(textContent(doc.mark(element)), step.text, step.exact);
      return found
        .flatMap(descendants)
        .filter((element) => matches(element) && !elementsOf(element).some(matches));
    }
    case 'filter':
      return found.filter((element) => keep(doc, element, step.filter));
    case 'and': {
      const other = new Set(resolve(doc, step.steps, scopes));
      return found.filter((element) => other.has(element));
    }
    case 'or':
      return [...found, ...resolve(doc, step.steps, scopes)];
    case 'nth': {
      const one = found.at(step.index);
      return one ? [one] : [];
    }
  }
}

/** The elements the steps find below `scopes`, in document order, each once. */
export function resolve(
  doc: Doc,
  steps: readonly Step[],
  scopes: Element[] = [doc.root],
): Element[] {
  let found = scopes;
  for (const step of steps) {
    found = [...new Set(apply(doc, found, step, scopes))].sort(
      (a, b) => doc.order(a) - doc.order(b),
    );
  }
  return found;
}
