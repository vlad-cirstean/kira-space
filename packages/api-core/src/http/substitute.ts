// A pipe (`{{name | transform}}`) is read after the scan: `parseReference` splits name and
// pipeline, and `resolve` applies it.
import { applyPipeline, isTransformName, type TransformName } from './transforms';

export type ReferenceKind = 'resolved' | 'deferred' | 'dynamic' | 'unknown';

export interface Reference {
  name: string;
  kind: ReferenceKind;
  /** Transform names, left to right; present only when non-empty, so stored requests stay
   * byte-identical. */
  pipeline?: readonly TransformName[];
}

export interface ParsedReference {
  /** The bare reference name: what classifyReference, the hover, the reveal loop and Go's stage
   * 2 key on. */
  name: string;
  /** The transform names, left to right; empty without a pipeline. */
  pipeline: readonly TransformName[];
  /** The normalized span `{{name | a | b}}`: the masking placeholder, so `{{a|b}}` and `{{ a | b
   * }}` match. */
  normalized: string;
}

/**
 * Splits `inner` into a name and a pipeline, all-or-nothing: unless every later segment is a
 * known transform, `inner` is the name.
 */
export function parseReference(inner: string): ParsedReference {
  if (inner.indexOf('|') === -1) {
    return { name: inner, pipeline: [], normalized: `{{${inner}}}` };
  }
  const segments = inner.split('|').map((s) => s.trim());
  const name = segments[0];
  const rest = segments.slice(1);
  if (name !== '' && rest.every(isTransformName)) {
    const pipeline = rest as TransformName[];
    return { name, pipeline, normalized: `{{${[name, ...pipeline].join(' | ')}}}` };
  }
  return { name: inner, pipeline: [], normalized: `{{${inner}}}` };
}

export interface SubstitutionResult {
  text: string;
  refs: Reference[];
}

/**
 * Resolves every `{{name}}` reference in `text` against `values`. A name in `secretNames` is
 * deferred (its plaintext never reaches the renderer); an unknown name, an unrecognised `$`
 * reference, an unterminated `{{` and an empty `{{}}` stay verbatim.
 *
 * Grammar: scan for `{{`, then the next `}}` (none: the rest is literal). The name is the trimmed
 * text between; no nesting (`{{a{{b}}}}` takes `a{{b`). One pass: a resolved value holding
 * `{{other}}` is not re-expanded here.
 *
 * Go's apivars.ResolveRequest runs a second pass over this output on purpose (`auth = Bearer
 * {{apiKey}}` works), so a nested verbatim secret name is still reported `deferred` (only when the
 * outer reference had no pipeline, which consumes the raw text first).
 *
 * `dynamic` is called once per `$` name occurrence, so a generated value is never re-scanned; a
 * `null` return acts as absent. Only send() supplies it, not the live preview.
 *
 * `sanitizeUnresolved` applies to `unknown` and `dynamic` spans left literal, never `deferred`
 * (Go finds those by exact name); it stops `{{name with spaces}}` injecting a raw space, `&`, `#`
 * or `=` into the URL.
 */
export function isDynamicReference(name: string): boolean {
  return name.startsWith('$') || name.startsWith('fake.');
}

/** A name is dynamic-shaped if `$`-prefixed (Postman) or `fake.`-prefixed; shared with Go's
 * resolve.go. */
export function classifyReference(
  name: string,
  values: Readonly<Record<string, string>>,
  secretNames: readonly string[],
): ReferenceKind {
  if (isDynamicReference(name)) return 'dynamic';
  if (secretNames.includes(name)) return 'deferred';
  if (Object.hasOwn(values, name)) return 'resolved';
  return 'unknown';
}

/** The three "no pipeline result" outcomes carry the resolved text, so the loop sanitizes once,
 * at the tail. */
function resolveOne(
  kind: ReferenceKind,
  name: string,
  pipeline: readonly TransformName[],
  values: Readonly<Record<string, string>>,
  dynamic?: (name: string) => string | null,
): { kind: ReferenceKind; text: string } {
  if (kind === 'dynamic') {
    // A generated value is final to every consumer, so it is 'resolved'; no fifth ReferenceKind.
    const generated = dynamic?.(name) ?? null;
    if (generated === null) return { kind: 'dynamic', text: '' };
    const applied = applyPipeline(pipeline, generated);
    // A transform that cannot be applied leaves the entire span verbatim and classifies the
    // reference unknown — nothing is emitted half-transformed.
    return applied !== null ? { kind: 'resolved', text: applied } : { kind: 'unknown', text: '' };
  }
  if (kind === 'resolved') {
    const applied = applyPipeline(pipeline, values[name]);
    return applied !== null ? { kind: 'resolved', text: applied } : { kind: 'unknown', text: '' };
  }
  return { kind: 'unknown', text: '' };
}

export function resolve(
  text: string,
  values: Readonly<Record<string, string>>,
  secretNames: readonly string[],
  dynamic?: (name: string) => string | null,
  sanitizeUnresolved?: (span: string) => string,
): SubstitutionResult {
  const refs: Reference[] = [];
  let out = '';
  let i = 0;

  while (i < text.length) {
    const open = text.indexOf('{{', i);
    if (open === -1) {
      out += text.slice(i);
      break;
    }
    const close = text.indexOf('}}', open + 2);
    if (close === -1) {
      out += text.slice(i);
      break;
    }
    out += text.slice(i, open);
    const inner = text.slice(open + 2, close).trim();
    const span = text.slice(open, close + 2);
    i = close + 2;

    if (inner === '') {
      out += span;
      continue;
    }
    const { name, pipeline } = parseReference(inner);
    // Omitted, not an empty array, so every existing corpus case stays deep-equal.
    const pushRef = (kind: ReferenceKind): void => {
      refs.push(pipeline.length > 0 ? { name, kind, pipeline } : { name, kind });
    };

    const kind = classifyReference(name, values, secretNames);
    if (kind === 'deferred') {
      pushRef('deferred');
      out += span;
      continue;
    }
    const outcome = resolveOne(kind, name, pipeline, values, dynamic);
    pushRef(outcome.kind);
    // Only without a pipeline: a transform consumes the raw text, mangling nested `{{...}}`.
    if (kind === 'resolved' && pipeline.length === 0 && secretNames.length > 0) {
      const value = values[name];
      if (value.includes('{{')) {
        const nested = resolve(value, {}, secretNames);
        for (const nref of nested.refs) {
          if (nref.kind === 'deferred') refs.push(nref);
        }
      }
    }
    out += outcome.kind === 'resolved' ? outcome.text : (sanitizeUnresolved?.(span) ?? span);
  }

  return { text: out, refs };
}

// `|` joins the set for `unknown` and uncatalogued `dynamic` spans, never `deferred`: a piped
// secret reaches Go's stage 2 intact.
const URL_UNSAFE_PATTERN = /[ \t\r\n&#=|]/g;
const URL_UNSAFE_ENCODED: Readonly<Record<string, string>> = {
  ' ': '%20',
  '\t': '%09',
  '\r': '%0D',
  '\n': '%0A',
  '&': '%26',
  '#': '%23',
  '=': '%3D',
  '|': '%7C',
};

/** `resolve`'s `sanitizeUnresolved` for a URL: percent-encodes only characters that would break
 * `url.Parse`'s RawQuery or the request line; everything else, `{{`/`}}` included, stays as
 * typed. */
export function sanitizeUrlSpan(span: string): string {
  return span.replace(URL_UNSAFE_PATTERN, (c) => URL_UNSAFE_ENCODED[c]);
}

/** One `splitTemplateSpans` span: a literal run or a whole `{{name}}`; `from`/`to` index the
 * original text (`input.slice(from, to) === text`). */
export interface TemplateSpan {
  text: string;
  isReference: boolean;
  from: number;
  to: number;
  name: string;
  pipeline?: readonly TransformName[];
}

/** Splits `text` into alternating literal and `{{...}}` reference spans, with the same
 * find-`{{`-then-find-`}}` grammar `resolve` walks (an empty `{{}}` is not a reference). */
export function splitTemplateSpans(text: string): TemplateSpan[] {
  const spans: TemplateSpan[] = [];
  let i = 0;
  while (i < text.length) {
    const open = text.indexOf('{{', i);
    if (open === -1) {
      spans.push({ text: text.slice(i), isReference: false, from: i, to: text.length, name: '' });
      break;
    }
    const close = text.indexOf('}}', open + 2);
    if (close === -1) {
      spans.push({ text: text.slice(i), isReference: false, from: i, to: text.length, name: '' });
      break;
    }
    if (open > i) {
      spans.push({ text: text.slice(i, open), isReference: false, from: i, to: open, name: '' });
    }
    const inner = text.slice(open + 2, close).trim();
    if (inner === '') {
      spans.push({
        text: text.slice(open, close + 2),
        isReference: false,
        from: open,
        to: close + 2,
        name: '',
      });
      i = close + 2;
      continue;
    }
    const { name, pipeline } = parseReference(inner);
    spans.push({
      text: text.slice(open, close + 2),
      isReference: true,
      from: open,
      to: close + 2,
      name,
      ...(pipeline.length > 0 ? { pipeline } : {}),
    });
    i = close + 2;
  }
  return spans;
}
