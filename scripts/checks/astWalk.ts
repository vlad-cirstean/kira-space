/** A small untyped walker over `@babel/parser`'s tree, shared by the spec guards. */
import { parse } from '@babel/parser';

export interface Node {
  type: string;
  start: number;
  end: number;
  // Babel nodes are walked by key; each user narrows on `type`.
  // biome-ignore lint/suspicious/noExplicitAny: no typed AST package is a dependency
  [key: string]: any;
}

export function parseTs(source: string): Node {
  return parse(source, { sourceType: 'module', plugins: ['typescript'] })
    .program as unknown as Node;
}

const SKIP = new Set(['loc', 'extra', 'leadingComments', 'trailingComments', 'innerComments']);

export function children(node: Node): Node[] {
  const out: Node[] = [];
  for (const [key, value] of Object.entries(node)) {
    if (SKIP.has(key)) continue;
    for (const item of Array.isArray(value) ? value : [value]) {
      if (item && typeof item === 'object' && typeof (item as Node).type === 'string') {
        out.push(item as Node);
      }
    }
  }
  return out;
}

/** Depth first, parents before children. `ancestors` ends with the direct parent. */
export function walk(
  node: Node,
  visit: (node: Node, ancestors: readonly Node[]) => void,
  ancestors: Node[] = [],
): void {
  visit(node, ancestors);
  ancestors.push(node);
  for (const child of children(node)) walk(child, visit, ancestors);
  ancestors.pop();
}

/** `a.b.c` as `'a.b.c'`; a call in the chain keeps only the names (`a.b().c` is `'a.b.c'`). */
export function dotted(node: Node | undefined): string {
  if (!node) return '';
  if (node.type === 'Identifier') return node.name;
  if (node.type === 'MemberExpression') {
    return `${dotted(node.object)}.${node.property.name ?? '[]'}`;
  }
  if (node.type === 'CallExpression') return dotted(node.callee);
  return '';
}

export const lineOf = (source: string, offset: number): number =>
  source.slice(0, offset).split('\n').length;
