// A pipe (`{{name | transform}}`) is read after the scan: `parseReference` splits the trimmed text into a name and an optional pipeline, and the three value-producing branches in `resolve` apply it.
import { applyPipeline, isTransformName, type TransformName } from './transforms';

export type ReferenceKind = 'resolved' | 'deferred' | 'dynamic' | 'unknown';

export interface Reference {
  name: string;
  kind: ReferenceKind;
  /** Transform names, left to right; present only when non-empty, so a reference with no pipeline
   *  reports exactly as before and stored requests stay byte-identical. */
  pipeline?: readonly TransformName[];
}

export interface ParsedReference {
  /** The bare reference name — what classifyReference, the hover, the reveal loop and Go's
   *  stage 2 all key on. Unchanged from today for a reference with no pipeline. */
  name: string;
  /** The transform names, left to right. Empty for today's references. */
  pipeline: readonly TransformName[];
  /** The normalized span `{{name | a | b}}`: one space either side of each `|`. The masking placeholder: two spellings of one span (`{{a|b}}`, `{{ a | b }}`) must not give two placeholders for identical wire bytes. */
  normalized: string;
}

/**
 * Splits `inner` (the trimmed text between `{{` and `}}`) into a bare name and an optional transform pipeline.
 *
 * 1. No `|`: `{name: inner, pipeline: [], normalized: '{{'+inner+'}}'}` via a fast `indexOf('|') === -1` path.
 * 2. Otherwise split on `|` and trim each segment. A non-empty first segment with every later one in the closed transform vocabulary parses.
 * 3. Otherwise `inner` is the name and the pipeline is empty. All-or-nothing keeps a variable named `a|b` resolving and turns a typo'd `{{token | base46}}` into an `unknown` reference named `token | base46`, not a half-parsed pipeline.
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
 * Resolves every `{{name}}` reference in `text` against `values`. A name in `secretNames` is deferred (a secret's plaintext never reaches the renderer); an unknown name, an unrecognised `$`-prefixed dynamic reference, an unterminated `{{` and an empty `{{}}` stay verbatim.
 *
 * Grammar: scan for `{{`, then the next `}}`; no `}}` means the rest is literal. The name is the trimmed text between; an empty name is not a reference. No nesting: `{{a{{b}}}}` takes `a{{b` as the name and passes through. One pass per call: a resolved value containing `{{other}}` is not re-expanded here.
 *
 * Go's apivars.ResolveRequest (stage 2) runs a second pass over this output, so a plain value holding a verbatim `{{secretName}}` is resolved there on purpose (`auth = Bearer {{apiKey}}` works). This call still reports that nested name as a `deferred` Reference (only when the outer reference had no pipeline, since a pipeline consumes the raw text first), so a caller deciding what to reveal from `refs` alone (curl.ts's Copy-as-curl dialog) agrees with stage 2.
 *
 * `dynamic`, when supplied, is called for every `$`-prefixed name once per occurrence (two `{{$guid}}` call it twice, as Postman does), so a generated value is never re-scanned for `{{`. A `null` return (uncatalogued name) acts as absent: the span stays verbatim, classified `dynamic`. Only send() supplies it, not HttpRequestView.vue's live preview.
 *
 * `sanitizeUnresolved`, when supplied, applies to a span left literal because nobody downstream resolves it: `unknown` and `dynamic`. A `deferred` span is never sanitized: Go's apivars.Resolve must find it by exact name. It stops a terminal `{{name with spaces}}` in a URL (state.ts's `resolveTabState`) injecting a raw space, `&`, `#` or `=` into `url.Parse`'s RawQuery or the request line.
 */
/** A name is dynamic-shaped if `$`-prefixed (Postman) or `fake.`-prefixed (this app's permanent alias namespace). `classifyReference` and Go's resolve.go share this predicate. */
export function isDynamicReference(name: string): boolean {
  return name.startsWith('$') || name.startsWith('fake.');
}

/** The classification `resolve` gives a name (dynamic-shaped: dynamic; secret: deferred; known value: resolved; else unknown), extracted so the highlighter (`variableHighlight.ts`), hover (`variableCompletion.ts`) and `resolve` agree on "unknown". A dynamic-shaped name is 'dynamic' whether or not catalogued: a presentation detail for HttpRequestView.vue, not a fifth kind. */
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

/** `resolve`'s three "no pipeline result" outcomes (still-dynamic, pipeline-failed, plain-unknown) carry the resolved text when there is one, so the loop applies the `sanitizeUnresolved` fallback once, at the tail. `dynamic` is still called at most once per occurrence. */
function resolveOne(
  kind: ReferenceKind,
  name: string,
  pipeline: readonly TransformName[],
  values: Readonly<Record<string, string>>,
  dynamic?: (name: string) => string | null,
): { kind: ReferenceKind; text: string } {
  if (kind === 'dynamic') {
    //     // A generated value is final from every consumer's view, which is what 'resolved' means. No fifth
    //     // ReferenceKind (Go's union would need one it could never produce).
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
    // Pipeline is omitted from the reported Reference, not an empty array, when there is
    // none — the property that keeps every existing corpus case deep-equal with no edit.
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
    // Only meaningful with no pipeline: a transform on the outer reference consumes the raw text,
    // so nested `{{...}}` syntax would be mangled before stage 2 sees it.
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

// `|` joins the set: it is not a legal URL character (RFC 3986). It applies to `unknown` and uncatalogued `dynamic` only, never `deferred`: a piped secret still reaches Go's stage 2 with its `|` intact.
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

/** `resolve`'s `sanitizeUnresolved` for a URL: percent-encodes only characters that would break `url.Parse`'s RawQuery or the request line; everything else, `{{`/`}}` included, stays as typed. */
export function sanitizeUrlSpan(span: string): string {
  return span.replace(URL_UNSAFE_PATTERN, (c) => URL_UNSAFE_ENCODED[c]);
}

/** One span of splitTemplateSpans' walk: `text` is the literal run, or the whole `{{name}}` for a reference. `from`/`to` are offsets into the original text (`input.slice(from, to) === text`, the invariant every consumer relies on). `name` is the bare name (`''` for a literal) and `pipeline`, present only when non-empty as in `Reference`, feeds the hover's chain line. Additive: `url.ts`'s `buildQuery` and `escape.ts`'s `goQueryEscape` read only `text` and `isReference`. */
export interface TemplateSpan {
  text: string;
  isReference: boolean;
  from: number;
  to: number;
  name: string;
  pipeline?: readonly TransformName[];
}

/** Splits `text` into alternating literal and `{{...}}` reference spans, with the same find-`{{`-then-find-`}}` grammar `resolve` walks (an empty `{{}}` is not a reference). */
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
