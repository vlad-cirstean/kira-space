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

// Variable lookups for the editor seams: `rangeHighlights`, `hoverAt`, `candidates`. In api/state/
// because http and gRPC views share it and biome.json bans their cross-imports.

const HOVER_VALUE_MAX_LENGTH = 200;

// Three classes: resolved and catalogued dynamic references share `.kira-ed-var`; uncatalogued
// dynamic paints like `unknown`.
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

// A name with `|` that never parsed as a pipeline has an unrecognised transform segment. Names the
// first offender.
function badTransformMessage(fullName: string): string {
  const segments = fullName.split('|').map((s) => s.trim());
  const rest = segments.slice(1);
  const bad = rest.find((s) => !isTransformName(s)) ?? (segments[0] === '' ? '' : rest.at(-1));
  return t('studio.api.hover.badTransform.hint', {
    name: bad ?? '',
    transforms: TRANSFORM_NAMES.join(', '),
  });
}

/**
 * Scope of a resolved name: reads environment rows directly; an `origin` map in `mergeVariableRows`
 * (shared with `send()`) is the wrong dependency direction.
 */
function scopeOf(name: string, environmentRows: ApiVariable[]): 'collection' | 'environment' {
  return environmentRows.some((v) => v.name === name) ? 'environment' : 'collection';
}

export interface VariableSupport {
  rangeHighlights: (doc: string) => readonly RangeHighlight[];
  /**
   * `null` when `offset` is outside a `{{...}}` reference. AutocompleteField.vue's hover panel
   * still renders every line flat.
   */
  hoverAt: (text: string, offset: number) => string[] | null;
  /**
   * `hoverAt`'s lookup, keeping a resolved value apart from its caption `lines`; `hoverAt` wraps it
   * so they never drift.
   */
  hoverInfo: (text: string, offset: number) => HoverInfo | null;
  /** Depends on whether the caret is before or after a `|` inside the reference. */
  candidates: (ctx: { text: string; from: number; word: string }) => Completion[];
}

interface HoverInfo {
  /** The resolved reference's value; absent for deferred, dynamic or unknown. */
  value?: string;
  /** The entire tooltip when `value` is absent, else a caption under it. */
  lines: string[];
}

// "After a `|`": a `|` between the nearest unclosed `{{` before `from` and the caret, as
// `templateToken` does.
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
    // A pipeline adds a line naming the chain; never for `unknown` or `deferred`.
    const chainLine = pipeline.length > 0 ? [`→ ${pipeline.join(' → ')}`] : [];
    switch (kind) {
      case 'resolved': {
        const raw = values[span.name] ?? '';
        // Show the piped result: the renderer has a non-secret's plaintext.
        const shown = pipeline.length > 0 ? (applyPipeline(pipeline, raw) ?? raw) : raw;
        // Pretty-print first, then length-cap, so indentation alone never truncates.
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
        // A secret's plaintext never enters the renderer: no value to show.
        return {
          lines:
            pipeline.length > 0
              ? [t('studio.api.hover.secretPiped.hint', { transforms: pipeline.join(', ') })]
              : [t('studio.api.hover.secret.hint')],
        };
      case 'dynamic': {
        // Only line 1: the dynamic catalogue has no descriptions, and the sample dialog needs an
        // async generator.
        const catalogued = isDynamicName(span.name) || isFakeName(span.name);
        return {
          lines: catalogued
            ? [t('studio.api.hover.dynamic.hint'), ...chainLine]
            : [t('studio.api.hover.unknownDynamic.hint')],
        };
      }
      case 'unknown':
        // A failed-pipeline name gets a second line naming the segment that is not a transform.
        return {
          lines: span.name.includes('|')
            ? [t('studio.api.hover.undefined.hint'), badTransformMessage(span.name)]
            : [t('studio.api.hover.undefined.hint')],
        };
    }
  }

  // AutocompleteField.vue's hover panel: flattens `value` onto the front of `lines`, as before
  // `hoverInfo`.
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
  // `fake.` is the only dynamic vocabulary offered. A stored `{{$randomEmail}}` still resolves but
  // is not suggested; Postman import rewrites it.
  const fakeCandidates: Completion[] = FAKE_NAMES.map((name) => ({
    label: name,
    detail: t('studio.api.variableCompletion.dynamic.label'),
    icon: 'symbol-variable',
  }));
  // Transform reminder shown right of its name.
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

// Adapters giving MonacoHost's `hoverSource`/`completionSources` seams the same `VariableSupport`
// data as AutocompleteField.

// Pure `(doc, offset) => ConsoleHoverInfo | null` for MonacoHost's hover; `value` renders as an
// inset block, `lines` as caption.
export function variableHoverSource(
  hoverInfo: VariableSupport['hoverInfo'],
): (doc: string, offset: number) => ConsoleHoverInfo | null {
  return (doc, offset) => {
    const info = hoverInfo(doc, offset);
    // No reference span: a point tooltip at `offset` re-triggers on mouse move, harmless since any
    // offset inside returns the same info.
    return info ? { from: offset, to: offset, lines: info.lines, value: info.value } : null;
  };
}

// Monaco's CompletionItemKind covers the two icons used for variable/transform candidates (see
// MonacoHost kindFor()).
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

// Only inside an unclosed `{{…}}` (`templateToken` is null elsewhere); jsonLanguage has no
// `autocomplete`, so this is the only source.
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
