import {
  applyPipeline,
  classifyReference,
  FAKE_NAMES,
  isDynamicName,
  isFakeName,
  isTransformName,
  type ReferenceKind,
  splitTemplateSpans,
  TRANSFORM_NAMES,
  type TransformName,
} from '@kira/api-core';
import type { ApiVariable } from '@shared/domain/variables';
import { t } from '@theme/i18n';
import { compareNatural } from '@workbench/behaviour/match';
import { type Completion, templateToken } from '@workbench/editor/fieldCompletion';
import type { RangeHighlight } from '@workbench/editor/ranges';
import { prettyJson } from '../../beautify';
import type { EditorCompletionSource } from '../../editor/completion';
import type { ConsoleHoverInfo } from '../../editor/hoverInfo';
import { mergeVariableRows } from './variables';

// Api-side data for the editor seams from the call already being made (each request view's `useVariableRows` observers passed into `variableSupport`): three pure, DOM-free lookups for colouring (`rangeHighlights`), hover (`hoverAt`) and `{{…}}` completion (`candidates`).
// Lives in api/state/ because both the http and gRPC views need it and biome.json bans views/grpcrequest/** from importing views/httprequest/**; may not import `workbench/**`.

const HOVER_VALUE_MAX_LENGTH = 200;

// Three classes: resolved and catalogued dynamic references (both yield a value) share `.kira-ed-var`; an uncatalogued dynamic reference paints like `unknown`. Catalogued means `isDynamicName` ($-prefixed) or `isFakeName` (fake.-prefixed).
function classFor(name: string, kind: ReferenceKind): string {
  switch (kind) {
    case 'resolved':
      return 'kira-ed-var';
    case 'deferred':
      return 'kira-ed-var-secret';
    case 'dynamic':
      return isDynamicName(name) || isFakeName(name) ? 'kira-ed-var' : 'kira-ed-var-unknown';
    case 'unknown':
      return 'kira-ed-var-unknown';
  }
}

// A name containing `|` that never parsed as a pipeline means some segment after the first is not a recognised transform (`classifyReference` sees the whole `token | base46` as the name). Names the first offender, or the first segment for the empty-name case (`{{ | upper}}`).
function badTransformMessage(fullName: string): string {
  const segments = fullName.split('|').map((s) => s.trim());
  const rest = segments.slice(1);
  const bad = rest.find((s) => !isTransformName(s)) ?? (segments[0] === '' ? '' : rest.at(-1));
  return t('studio.api.hover.badTransform.hint', {
    name: bad ?? '',
    transforms: TRANSFORM_NAMES.join(', '),
  });
}

/** Which scope a resolved name came from, for the hover's second line: tests membership in the caller's environment rows directly, since widening `mergeVariableRows` (which `send()` also uses) with an `origin` map for a tooltip is the wrong dependency direction. */
function scopeOf(name: string, environmentRows: ApiVariable[]): 'collection' | 'environment' {
  return environmentRows.some((v) => v.name === name) ? 'environment' : 'collection';
}

export interface VariableSupport {
  rangeHighlights: (doc: string) => readonly RangeHighlight[];
  /** `null` when `offset` is not inside a `{{...}}` reference (closes the hover). AutocompleteField.vue's hover panel (plain `<input>` fields) still calls it and renders every line flat; the Monaco tooltip uses `hoverInfo`'s value/caption split. */
  hoverAt: (text: string, offset: number) => string[] | null;
  /** `hoverAt`'s lookup, keeping a resolved reference's value (`prettyJson` when JSON) apart from its explanation (`lines`, the caption); `value` is `undefined` for other kinds. `hoverAt` wraps this so the two never drift. */
  hoverInfo: (text: string, offset: number) => HoverInfo | null;
  /** A function of the token's context, not a static array: the list depends on whether the caret is
   *  before or after a `|` inside the reference. */
  candidates: (ctx: { text: string; from: number; word: string }) => Completion[];
}

interface HoverInfo {
  /** The reference's own value, present only for a 'resolved' reference with a value to show (never deferred, dynamic or unknown, which only have an explanation). */
  value?: string;
  /** The explanation — the *entire* tooltip content when `value` is absent, a caption underneath
   *  it otherwise. */
  lines: string[];
}

// "After a `|`" is decided like `templateToken` decides "inside an unclosed reference": is there a
// `|` between the nearest unclosed `{{` at or before `from` and the caret.
function isAfterPipe(text: string, from: number): boolean {
  const before = text.slice(0, from);
  const open = before.lastIndexOf('{{');
  if (open === -1) return false;
  return before.indexOf('|', open) !== -1;
}

export function variableSupport(
  collectionRows: ApiVariable[],
  environmentRows: ApiVariable[],
): VariableSupport {
  const { values, secretNames } = mergeVariableRows(collectionRows, environmentRows);

  function rangeHighlights(doc: string): readonly RangeHighlight[] {
    return splitTemplateSpans(doc)
      .filter((span) => span.isReference)
      .map((span) => ({
        from: span.from,
        to: span.to,
        class: classFor(span.name, classifyReference(span.name, values, secretNames)),
      }));
  }

  function hoverInfo(text: string, offset: number): HoverInfo | null {
    const span = splitTemplateSpans(text).find(
      (s) => s.isReference && offset >= s.from && offset < s.to,
    );
    if (!span) return null;
    const kind = classifyReference(span.name, values, secretNames);
    const pipeline = span.pipeline ?? [];
    // A reference with a pipeline gets one more line naming the chain in order; never for `unknown` (its whole "token | base46" string became the name) or `deferred` (folded into that branch's sentence).
    const chainLine = pipeline.length > 0 ? [`→ ${pipeline.join(' → ')}`] : [];
    switch (kind) {
      case 'resolved': {
        const raw = values[span.name] ?? '';
        // The renderer has the plaintext for a non-secret, so show the piped RESULT, more useful than
        // the untransformed input.
        const shown = pipeline.length > 0 ? (applyPipeline(pipeline, raw) ?? raw) : raw;
        // Pretty-printed first (`prettyJson` re-indents JSON-shaped values), then length-capped: a value that exceeds HOVER_VALUE_MAX_LENGTH only through indentation whitespace should not be truncated.
        const formatted = prettyJson(shown);
        const truncated =
          formatted.length > HOVER_VALUE_MAX_LENGTH
            ? `${formatted.slice(0, HOVER_VALUE_MAX_LENGTH)}…`
            : formatted;
        return {
          value: truncated,
          lines: [
            scopeOf(span.name, environmentRows) === 'environment'
              ? t('studio.api.hover.environmentVariable.label')
              : t('studio.api.hover.collectionVariable.label'),
            ...chainLine,
          ],
        };
      }
      case 'deferred':
        // A secret's plaintext never enters the renderer, so there is no value to show, transformed or not.
        return {
          lines:
            pipeline.length > 0
              ? [t('studio.api.hover.secretPiped.hint', { transforms: pipeline.join(', ') })]
              : [t('studio.api.hover.secret.hint')],
        };
      case 'dynamic': {
        // Only line 1 is shown: the catalogue (api-core's dynamic/catalog.ts) has no description strings, and DynamicValuesDialog.vue's sample needs an async generator this synchronous hover cannot run.
        const catalogued = isDynamicName(span.name) || isFakeName(span.name);
        return {
          lines: catalogued
            ? [t('studio.api.hover.dynamic.hint'), ...chainLine]
            : [t('studio.api.hover.unknownDynamic.hint')],
        };
      }
      case 'unknown':
        // A name shaped like a failed pipeline (has `|` but never parsed) gets a second line naming
        // the segment that is not a real transform.
        return {
          lines: span.name.includes('|')
            ? [t('studio.api.hover.undefined.hint'), badTransformMessage(span.name)]
            : [t('studio.api.hover.undefined.hint')],
        };
    }
  }

  // AutocompleteField.vue's separate hover panel: flattens `value` back onto the front of `lines` so its output is byte-identical to before hoverInfo existed (it renders every line alike).
  function hoverAt(text: string, offset: number): string[] | null {
    const info = hoverInfo(text, offset);
    if (!info) return null;
    return info.value !== undefined ? [info.value, ...info.lines] : info.lines;
  }

  const varCandidates: Completion[] = [
    ...Object.keys(values).map((name) => ({
      label: name,
      detail: t('studio.api.variableCompletion.variable.label'),
      icon: 'symbol-variable',
    })),
    ...secretNames.map((name) => ({
      label: name,
      detail: t('common.secret.label'),
      icon: 'symbol-variable',
    })),
  ].sort((a, b) => compareNatural(a.label, b.label));
  // `fake.` is the only dynamic vocabulary offered. A stored `{{$randomEmail}}` still resolves, paints as catalogued (`classFor`) and hovers, but is not suggested; a Postman import rewrites it to its `fake.` equivalent (api/state/collections.ts).
  const fakeCandidates: Completion[] = FAKE_NAMES.map((name) => ({
    label: name,
    detail: t('studio.api.variableCompletion.dynamic.label'),
    icon: 'symbol-variable',
  }));
  // One-line reminder of each transform, shown right of its name like `variable`/`secret`/`dynamic`.
  const TRANSFORM_DETAILS: Record<TransformName, string> = {
    base64: t('studio.api.variableCompletion.base64.label'),
    base64decode: t('studio.api.variableCompletion.base64decode.label'),
    upper: t('studio.api.variableCompletion.upper.label'),
    lower: t('studio.api.variableCompletion.lower.label'),
    urlencode: t('studio.api.variableCompletion.urlencode.label'),
    urldecode: t('studio.api.variableCompletion.urldecode.label'),
  };
  const transformCandidates: Completion[] = TRANSFORM_NAMES.map((name) => ({
    label: name,
    detail: TRANSFORM_DETAILS[name],
    icon: 'symbol-method',
  }));
  const nameCandidates = [...varCandidates, ...fakeCandidates];

  function candidates(ctx: { text: string; from: number; word: string }): Completion[] {
    return isAfterPipe(ctx.text, ctx.from) ? transformCandidates : nameCandidates;
  }

  return {
    rangeHighlights,
    hoverAt,
    hoverInfo,
    candidates,
  };
}

// The request body editors are where users write most {{variables}}; these adapters give MonacoHost's `hoverSource`/`completionSources` seams the same `VariableSupport` data the plain AutocompleteField fields use.

// A pure `(doc, offset) => ConsoleHoverInfo | null` for MonacoHost.vue's hover provider; takes `hoverInfo` (not `hoverAt`) so `value` renders as its own inset block and `lines` as the caption.
export function variableHoverSource(
  hoverInfo: VariableSupport['hoverInfo'],
): (doc: string, offset: number) => ConsoleHoverInfo | null {
  return (doc, offset) => {
    const info = hoverInfo(doc, offset);
    // hoverInfo has no notion of the reference's span (AutocompleteField.vue's hover panel makes the same simplification): a point tooltip at `offset` re-triggers as the mouse moves, harmless since any offset inside the reference returns the same info.
    return info ? { from: offset, to: offset, lines: info.lines, value: info.value } : null;
  };
}

// Monaco's own CompletionItemKind covers exactly the two icons this app's own Completion.icon
// values use for a variable/transform candidate (MonacoHost.vue's own kindFor()).
function completionType(icon: string | undefined): 'variable' | 'method' | undefined {
  switch (icon) {
    case 'symbol-variable':
      return 'variable';
    case 'symbol-method':
      return 'method';
    default:
      return undefined;
  }
}

// Fires only inside an unclosed `{{…}}` (`templateToken` returns null elsewhere), as AutocompleteField's variable fields do; jsonLanguage has no `autocomplete` data, so this is the only source for every `code` language and `raw`.
export function variableCompletionSource(
  candidates: VariableSupport['candidates'],
): EditorCompletionSource {
  return ({ doc, offset }) => {
    const token = templateToken(doc, offset);
    if (!token) return null;
    const list = candidates({ text: doc, from: token.from, word: token.word });
    if (list.length === 0) return null;
    return {
      from: token.from,
      options: list.map((c) => ({
        label: c.label,
        insert: c.insert ?? c.label,
        detail: c.detail,
        type: completionType(c.icon),
      })),
    };
  };
}
