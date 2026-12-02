import { mkdirSync, writeFileSync } from 'node:fs';
import { dirname } from 'node:path';
import type { Page } from '@playwright/test';

export interface StyleDump {
  /** Dedup table: id to sorted `prop:value` lines. */
  readonly table: readonly string[];
  /** Element key (plus `::before` / `::after` suffix) to table id. */
  readonly elements: Readonly<Record<string, number>>;
}

/** Serialises every element's computed style so a CSS conversion can be diffed before and after. */
export async function dumpComputedStyles(page: Page, file: string): Promise<void> {
  const dump = await page.evaluate((): StyleDump => {
    const table: string[] = [];
    const ids = new Map<string, number>();
    const elements: Record<string, number> = {};
    const intern = (cs: CSSStyleDeclaration): number => {
      const lines: string[] = [];
      for (let i = 0; i < cs.length; i++) {
        const prop = cs.item(i);
        lines.push(`${prop}:${cs.getPropertyValue(prop)}`);
      }
      const text = lines.sort((a, b) => (a < b ? -1 : a > b ? 1 : 0)).join('\n');
      let id = ids.get(text);
      if (id === undefined) {
        id = table.length;
        table.push(text);
        ids.set(text, id);
      }
      return id;
    };
    const keyOf = (el: Element): string => {
      const parts: string[] = [];
      for (let cur: Element | null = el; cur; cur = cur.parentElement) {
        const tag = cur.tagName.toLowerCase();
        const tid = cur.getAttribute('data-testid');
        let n = 1;
        for (let s = cur.previousElementSibling; s; s = s.previousElementSibling) {
          if (s.tagName === cur.tagName) n++;
        }
        parts.unshift(`${tag}${tid ? `[data-testid=${tid}]` : ''}:nth-of-type(${n})`);
      }
      return parts.join('>');
    };
    for (const el of document.querySelectorAll('*')) {
      const key = keyOf(el);
      elements[key] = intern(getComputedStyle(el));
      for (const pseudo of ['::before', '::after'] as const) {
        const cs = getComputedStyle(el, pseudo);
        if (cs.content !== 'none' && cs.content !== 'normal') elements[key + pseudo] = intern(cs);
      }
    }
    return { table, elements };
  });
  mkdirSync(dirname(file), { recursive: true });
  writeFileSync(file, JSON.stringify(dump));
}
