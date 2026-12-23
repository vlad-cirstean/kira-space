/** The one reader of the CSS a spec writes: `css-what` tokens, after the split at Playwright's
 * `>>`. The GPUI selector check and N28 both read these. */
import { isTraversal, parse, type Selector } from 'css-what';

/** Cuts `text` at each top-level occurrence of `separator`, quotes and brackets respected. */
export function splitTopLevel(text: string, separator: string): string[] {
  const parts: string[] = [];
  let quote = '';
  let depth = 0;
  let from = 0;
  for (let i = 0; i < text.length; i++) {
    const c = text[i];
    if (quote) {
      if (c === '\\') i++;
      else if (c === quote) quote = '';
    } else if (c === '"' || c === "'") quote = c;
    else if (c === '[' || c === '(') depth++;
    else if (c === ']' || c === ')') depth--;
    else if (depth === 0 && text.startsWith(separator, i)) {
      parts.push(text.slice(from, i));
      from = i + separator.length;
      i = from - 1;
    }
  }
  parts.push(text.slice(from));
  return parts.map((part) => part.trim());
}

export interface CssAttribute {
  name: string;
  value: string;
  /** `.x` and `#x` are their own forms; `[class=x]` is an attribute. */
  form: 'class' | 'id' | 'attribute';
  /** `[name="value"]`, not a substring or presence test. */
  exact: boolean;
}

/** What one element must be: the simple selectors between two combinators. */
export interface CssCompound {
  tags: string[];
  attributes: CssAttribute[];
}

function collect(sequences: readonly (readonly Selector[])[], into: CssCompound[]): void {
  for (const sequence of sequences) {
    let compound: CssCompound = { tags: [], attributes: [] };
    const flush = (): void => {
      if (compound.tags.length > 0 || compound.attributes.length > 0) into.push(compound);
      compound = { tags: [], attributes: [] };
    };
    for (const token of sequence) {
      if (isTraversal(token)) flush();
      else if (token.type === 'tag') compound.tags.push(token.name);
      else if (token.type === 'attribute') {
        const short = token.ignoreCase === 'quirks';
        compound.attributes.push({
          name: token.name,
          value: token.value,
          form: !short ? 'attribute' : token.name === 'class' ? 'class' : 'id',
          exact: token.action === 'equals',
        });
      } else if (token.type === 'pseudo' && Array.isArray(token.data)) {
        // `:not(..)` and `:has(..)` speak of other elements, or of what this one is not.
        collect(token.data, into);
      }
    }
    flush();
  }
}

/** Every compound of one CSS selector, nested ones included. Throws on text that is no CSS. */
export function compoundsOf(css: string): CssCompound[] {
  const out: CssCompound[] = [];
  collect(parse(css), out);
  return out;
}
