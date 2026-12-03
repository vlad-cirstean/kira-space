/**
 * The pure half of `SearchResults.vue`: grouping (local branches / remote branches / tags /
 * commits), per-section caps and the two honesty footers, out of the template as `refListModel.ts`
 * does for `RefsPopover.vue`. Nothing is Vue-reactive: inputs are unwrapped data.
 */
import type { SearchField, SearchScope } from '@kira/git-core';
import type { RefRow } from '@kira/git-ipc';
import { type HostWordsSource, hostWords, type MessageKey, t } from '@theme/i18n';
import type { CommitHit, RefHit, SearchRunResult } from '../state/search.ts';
import { capItems, REF_LIST_SECTION_CAP } from './refListModel.ts';

/** One dropdown row, tagged by which half of `SearchState` it came from, so
 *  `SearchResults.vue`'s select handler tells `RefHit` from `CommitHit` without a lookup. `id` is
 *  the stable DOM id behind `:id` and `aria-activedescendant` (on `SearchBox.vue`'s input, the
 *  focused element in the ARIA combobox pattern). */
export type SearchOption =
  | { readonly kind: 'ref'; readonly id: string; readonly hit: RefHit }
  | { readonly kind: 'commit'; readonly id: string; readonly hit: CommitHit };

function refOptionId(ref: RefRow): string {
  return `git-search-option-ref-${ref.refname}`;
}

function commitOptionId(hit: CommitHit): string {
  return `git-search-option-commit-${hit.sha}`;
}

interface SearchResultsSection {
  readonly title: string;
  readonly options: readonly SearchOption[];
  readonly hiddenCount: number;
}

export interface SearchResultsModel {
  /** Refs first, grouped and labelled by kind so a tag and a branch of one name are not confused;
   *  empty groups are omitted. */
  readonly sections: readonly SearchResultsSection[];
  /** Every visible option, refs-then-commits, section order preserved — what `SearchBox.vue`'s
   *  own arrow-key handler walks; a flat list because "next option" crosses section boundaries. */
  readonly flatOptions: readonly SearchOption[];
  /** "Searched N of M loaded commits" — set only when the client-side time box (hard part 4)
   *  actually fired; a scan that reached every loaded row has nothing to disclose. */
  readonly loadedFooter: string | undefined;
  /** "N more matches in history", set only when the tail's result cap truncated a larger total.
   *  `search.run` takes a `limit`, not a cursor, so this is disclosure: narrowing the query is the
   *  only way past the cap. */
  readonly tailFooter: string | undefined;
  /** Set for `tail?.kind === 'invalidPattern'` (regexp2 rejected a pattern V8 accepted) and when
   *  the tail request failed (`tailError`). The loaded-commit half stays complete; this explains
   *  why the tail (and any body-only match) is missing. */
  readonly tailNotice: string | undefined;
}

/** A hit's field list as one short label ("matched: body"), for a hit that matched outside the
 *  subject/ref-name. `undefined` when `subject`/`refName` is present: that is the visible text. */
const FIELD_LABEL_KEYS = {
  subject: 'common.field.subject.label',
  body: 'common.body.label',
  authorName: 'common.field.author.label',
  authorEmail: 'git.search.field.authorEmail.label',
  committerName: 'git.commit.committer.label',
  committerEmail: 'git.search.field.committerEmail.label',
  sha: 'git.search.field.sha.label',
  refName: 'common.field.name.label',
  tagAnnotation: 'git.search.field.tagMessage.label',
  changeRequestNumber: 'git.search.field.changeRequestNumber.label',
  changeRequestTitle: 'git.search.field.changeRequestTitle.label',
} as const satisfies Record<SearchField, MessageKey>;

export function fieldLabel(
  fields: readonly SearchField[],
  host?: HostWordsSource | null,
): string | undefined {
  const other = fields.filter((f) => f !== 'subject' && f !== 'refName');
  if (other.length === 0) return undefined;
  const { changeRequestShort } = hostWords(host);
  return other.map((f) => t(FIELD_LABEL_KEYS[f], { changeRequestShort })).join(', ');
}

const SEARCH_SECTION_CAP = REF_LIST_SECTION_CAP;

function buildRefSection(title: string, hits: readonly RefHit[]): SearchResultsSection | undefined {
  if (hits.length === 0) return undefined;
  const { visible, hiddenCount } = capItems(hits, SEARCH_SECTION_CAP);
  return {
    title,
    hiddenCount,
    options: visible.map((hit) => ({ kind: 'ref', id: refOptionId(hit.ref), hit }) as const),
  };
}

function buildCommitSection(hits: readonly CommitHit[]): SearchResultsSection | undefined {
  if (hits.length === 0) return undefined;
  const { visible, hiddenCount } = capItems(hits, SEARCH_SECTION_CAP);
  return {
    title: t('common.module.commits.label'),
    hiddenCount,
    options: visible.map((hit) => ({ kind: 'commit', id: commitOptionId(hit), hit }) as const),
  };
}

export interface SearchResultsInput {
  readonly scope: SearchScope;
  readonly refHits: readonly RefHit[];
  readonly commitHits: readonly CommitHit[];
  /** `LoadedScanResult`, read only for `complete`/`scannedRows`; loosely typed so a caller need not
   *  import `@kira/git-core`. */
  readonly loaded: { readonly complete: boolean; readonly scannedRows: number } | undefined;
  readonly loadedRowCount: number;
  readonly tail: SearchRunResult | undefined;
  /** `SearchState.tailError`. */
  readonly tailError?: string | undefined;
}

export function buildSearchResultsModel(input: SearchResultsInput): SearchResultsModel {
  const sections: SearchResultsSection[] = [];
  if (input.scope !== 'commits') {
    const branches = input.refHits.filter((h) => h.ref.kind === 'branch');
    const remotes = input.refHits.filter((h) => h.ref.kind === 'remoteBranch');
    const tags = input.refHits.filter((h) => h.ref.kind === 'tag');
    for (const section of [
      buildRefSection(t('common.module.branches.label'), branches),
      buildRefSection(t('git.picker.remoteBranches.label'), remotes),
      buildRefSection(t('git.tag.list.label'), tags),
    ]) {
      if (section) sections.push(section);
    }
  }
  if (input.scope !== 'refs') {
    const commitSection = buildCommitSection(input.commitHits);
    if (commitSection) sections.push(commitSection);
  }

  const loaded = input.loaded;
  const loadedFooter =
    loaded !== undefined && !loaded.complete
      ? t('git.search.loadedFooter.status', {
          scanned: loaded.scannedRows,
          count: input.loadedRowCount,
        })
      : undefined;

  const tail = input.tail;
  const tailFooter =
    tail?.kind === 'ok' && tail.truncated
      ? t('git.search.tailFooter.status', { count: tail.total - tail.hits.length })
      : undefined;
  const tailNotice =
    tail?.kind === 'invalidPattern'
      ? tail.message
      : input.tailError !== undefined
        ? t('git.search.tailFailed.error', { error: input.tailError })
        : undefined;

  return {
    sections,
    flatOptions: sections.flatMap((section) => section.options),
    loadedFooter,
    tailFooter,
    tailNotice,
  };
}
