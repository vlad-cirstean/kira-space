import uFuzzy from '@leeoniya/ufuzzy';
import { type HighlightPart, matchesQuery } from '../behaviour/match';
import type { PickerGroup, PickerOption } from './pickerOptions';

export interface RankedOption {
  option: PickerOption;
  /** The label split at the matched runs; one plain part without a label match. */
  parts: HighlightPart[];
  /** Leads an empty-query list ahead of the groups: current branch, recent picks. */
  lead: boolean;
}

export interface RankedOptions {
  ordered: RankedOption[];
  /** An option label equals the trimmed query. */
  exact: boolean;
  /** Headed by `groups`: an empty query only; a query dissolves them. */
  grouped: boolean;
}

export interface RankLead {
  current?: ReadonlySet<string>;
  recent?: readonly string[];
}

const RECENT_SHOWN = 5;
// Terms of a query matched in any order (up to 3 permutations of 3!); past INFO_LIMIT hits the
// matcher skips ranking and ranges.
const OUT_OF_ORDER_TERMS = 3;
const INFO_LIMIT = 5000;

const matcher = new uFuzzy({ intraMode: 1 });
const labelsOf = new WeakMap<readonly PickerOption[], string[]>();

function labels(options: readonly PickerOption[]): string[] {
  let hay = labelsOf.get(options);
  if (!hay) {
    hay = options.map((o) => o.label);
    labelsOf.set(options, hay);
  }
  return hay;
}

const plain = (option: PickerOption, lead = false): RankedOption => ({
  option,
  parts: [{ text: option.label, match: false }],
  lead,
});

function partsOf(label: string, ranges: readonly number[]): HighlightPart[] {
  const out: HighlightPart[] = [];
  let at = 0;
  for (let i = 0; i + 1 < ranges.length; i += 2) {
    const from = ranges[i] ?? 0;
    const to = ranges[i + 1] ?? from;
    if (from > at) out.push({ text: label.slice(at, from), match: false });
    out.push({ text: label.slice(from, to), match: true });
    at = to;
  }
  if (at < label.length) out.push({ text: label.slice(at), match: false });
  return out;
}

/** Empty query: lead (current, then recent picks) then `groups` order, caller order inside a group.
 * Query: label hits by fuzzy rank, exact label first, then options whose detail, subtitle or
 * keywords contain the query; groups dissolve. */
export function rankOptions(
  options: readonly PickerOption[],
  groups: readonly PickerGroup[],
  query: string,
  lead: RankLead = {},
): RankedOptions {
  const needle = query.trim();
  if (needle === '')
    return { ordered: emptyQuery(options, groups, lead), exact: false, grouped: true };

  const hay = labels(options);
  const [idxs, info, order] = matcher.search(hay, needle, OUT_OF_ORDER_TERMS, INFO_LIMIT);
  const hits: RankedOption[] = [];
  const taken = new Set<number>();
  const add = (at: number, ranges: readonly number[]) => {
    const option = options[at];
    if (!option) return;
    taken.add(at);
    hits.push({
      option,
      parts: ranges.length ? partsOf(option.label, ranges) : plain(option).parts,
      lead: false,
    });
  };
  if (idxs && info && order) for (const o of order) add(info.idx[o] ?? 0, info.ranges[o] ?? []);
  else if (idxs) for (const at of idxs) add(at, []); // more hits than INFO_LIMIT: unranked
  const lower = needle.toLowerCase();
  const exactAt = hits.findIndex((h) => h.option.label.toLowerCase() === lower);
  if (exactAt > 0) hits.unshift(...hits.splice(exactAt, 1));
  options.forEach((o, i) => {
    if (taken.has(i)) return;
    const text = [o.detail ?? '', o.subtitle ?? '', ...(o.keywords ?? [])].join('\n');
    if (matchesQuery(text, needle)) hits.push(plain(o));
  });
  return { ordered: hits, exact: options.some((o) => o.label === needle), grouped: false };
}

function emptyQuery(
  options: readonly PickerOption[],
  groups: readonly PickerGroup[],
  lead: RankLead,
): RankedOption[] {
  const byValue = new Map(options.map((o) => [o.value, o]));
  const leading: PickerOption[] = [];
  const used = new Set<string>();
  const lift = (o: PickerOption | undefined) => {
    if (o && !used.has(o.value)) {
      used.add(o.value);
      leading.push(o);
    }
  };
  for (const o of options) if (lead.current?.has(o.value)) lift(o);
  let recents = 0;
  for (const value of lead.recent ?? []) {
    const o = byValue.get(value);
    if (recents >= RECENT_SHOWN || !o || o.disabled || used.has(value)) continue;
    recents++;
    lift(o);
  }
  const known = new Set(groups.map((g) => g.id));
  const buckets = new Map<string, PickerOption[]>([['', []]]);
  for (const g of groups) buckets.set(g.id, []);
  for (const o of options) {
    if (used.has(o.value)) continue;
    buckets.get(o.group !== undefined && known.has(o.group) ? o.group : '')?.push(o);
  }
  return [
    ...leading.map((o) => plain(o, true)),
    ...[...buckets.values()].flat().map((o) => plain(o)),
  ];
}

export interface PickerSection {
  id: string;
  label: string;
  options: RankedOption[];
}

/** Splits an ordered slice back into headed sections; the lead has no heading. */
export function sectionize(
  ordered: readonly RankedOption[],
  groups: readonly PickerGroup[],
): PickerSection[] {
  const sections: PickerSection[] = [];
  for (const r of ordered) {
    const g = r.option.group;
    const id = !r.lead && g !== undefined && groups.some((x) => x.id === g) ? g : '';
    const last = sections.at(-1);
    if (last?.id === id) last.options.push(r);
    else sections.push({ id, label: groups.find((x) => x.id === id)?.label ?? '', options: [r] });
  }
  return sections;
}
