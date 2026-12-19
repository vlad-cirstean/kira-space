import { type MessageKey, type MessageParams, t } from '@theme/i18n';
import { ICON } from '@theme/icons';
import type { StatusTone } from '@theme/lib/statusTone';
import type { Tone } from '../board/actions';

// One pull request status table: shape is the state, corner dot the checks, tone ranks conflicts,
// review, auto-merge.

export interface PrStatus {
  state: string;
  checksState?: string;
  reviewDecision?: string;
  mergeable?: string;
  autoMerge?: boolean;
  /** The host's totals; absent when it does not say. */
  comments?: number;
  reviews?: number;
}

type PrState = 'open' | 'draft' | 'merged' | 'closed';

const PR_STATE_GLYPH: Record<PrState, { icon: string; tone: Tone; label: MessageKey }> = {
  open: { icon: 'git-pull-request', tone: 'blue', label: 'common.action.open.label' },
  draft: { icon: 'git-pull-request-draft', tone: 'grey', label: 'common.draft.status' },
  merged: { icon: 'git-merge', tone: 'purple', label: 'common.merged.status' },
  closed: {
    icon: 'git-pull-request-closed',
    tone: 'grey',
    label: 'space.common.changeRequest.closedUnmerged.status',
  },
};

const isPrState = (state: string): state is PrState => state in PR_STATE_GLYPH;

export const prStateLabel = (state: string): string =>
  isPrState(state) ? t(PR_STATE_GLYPH[state].label) : state;

type CheckKey = 'success' | 'failure' | 'error' | 'pending' | 'expected' | 'skipped' | 'neutral';
type DotTone = 'ok' | 'error' | 'warn';

/** One CI state: `icon`, `tone`, `label` draw a check row; `rollup`/`dot` draw the glyph's checks
 * part (neither: no badge). */
const CHECK_GLYPH: Record<
  CheckKey,
  { icon: string; tone: StatusTone; label: MessageKey; rollup?: MessageKey; dot?: DotTone }
> = {
  success: {
    icon: ICON.success,
    tone: 'ok',
    label: 'space.common.changeRequest.check.passed.status',
    rollup: 'space.common.changeRequest.checks.passed.status',
    dot: 'ok',
  },
  failure: {
    icon: ICON.error,
    tone: 'error',
    label: 'common.state.failed.status',
    rollup: 'space.common.changeRequest.checks.failed.status',
    dot: 'error',
  },
  error: {
    icon: ICON.error,
    tone: 'error',
    label: 'space.common.changeRequest.check.errored.status',
    rollup: 'space.common.changeRequest.checks.failed.status',
    dot: 'error',
  },
  pending: {
    icon: 'clock',
    tone: 'warn',
    label: 'common.state.pending.status',
    rollup: 'space.common.changeRequest.checks.running.status',
    dot: 'warn',
  },
  expected: {
    icon: 'clock',
    tone: 'warn',
    label: 'common.state.pending.status',
    rollup: 'space.common.changeRequest.checks.expected.status',
    dot: 'warn',
  },
  skipped: { icon: 'debug-step-over', tone: 'neutral', label: 'common.skipped.status' },
  neutral: {
    icon: 'circle-outline',
    tone: 'neutral',
    label: 'space.common.changeRequest.check.neutral.status',
  },
};

function checkKey(raw: string | undefined): CheckKey | null {
  const key = (raw ?? '').toLowerCase();
  return key in CHECK_GLYPH ? (key as CheckKey) : null;
}

type ReviewKey = 'approved' | 'changesRequested' | 'reviewRequired';

const REVIEW_GLYPH: Record<ReviewKey, { icon: string; tone: StatusTone; label: MessageKey }> = {
  approved: {
    icon: ICON.success,
    tone: 'ok',
    label: 'space.common.changeRequest.review.approved.status',
  },
  changesRequested: {
    icon: 'request-changes',
    tone: 'warn',
    label: 'space.common.changeRequest.review.changesRequested.status',
  },
  reviewRequired: {
    icon: 'eye',
    tone: 'neutral',
    label: 'space.common.changeRequest.review.required.status',
  },
};

const REVIEW_DECISION: Record<string, ReviewKey> = {
  APPROVED: 'approved',
  CHANGES_REQUESTED: 'changesRequested',
  REVIEW_REQUIRED: 'reviewRequired',
};

/** The host's review rollup; `''` and unknown are `null`. */
const reviewKey = (raw: string | undefined): ReviewKey | null => REVIEW_DECISION[raw ?? ''] ?? null;

type MergeableKey = 'mergeable' | 'conflicting';

const MERGEABLE_GLYPH: Record<MergeableKey, { tone: StatusTone; label: MessageKey }> = {
  mergeable: { tone: 'ok', label: 'space.common.changeRequest.mergeable.clean.status' },
  conflicting: { tone: 'error', label: 'space.common.changeRequest.mergeable.conflicting.status' },
};

const isMergeable = (raw: string | undefined): raw is MergeableKey =>
  raw === 'mergeable' || raw === 'conflicting';

const AUTO_MERGE_LABEL: MessageKey = 'space.common.changeRequest.autoMerge.on.status';

type PrPart = 'checks' | 'review' | 'mergeable' | 'autoMerge' | 'comments' | 'reviews';

export interface PrGlyphModel {
  icon: string;
  tone: Tone;
  /** Open and draft only; `pending` pulses. */
  checks: { key: CheckKey; dot: DotTone; pending: boolean } | null;
  review: ReviewKey | null;
  mergeable: MergeableKey | null;
  autoMerge: boolean;
  comments: number | null;
  reviews: number | null;
  /** Reported parts after the state, in tooltip order: checks, review, conflicts, auto-merge, then
   * comment and review totals (every state). */
  lines: {
    part: PrPart;
    value: string;
    label: MessageKey;
    tone: StatusTone;
    vars?: MessageParams;
    /** Tooltip row: the fact's name and its short value. */
    rowLabel: MessageKey;
    rowValue: string;
  }[];
}

/** Shape is the state; tone is the first of conflicts (red), changes requested (amber), auto-merge
 * (purple), approved (green), else the state's. */
export function prGlyph(s: PrStatus): PrGlyphModel {
  const base = isPrState(s.state)
    ? PR_STATE_GLYPH[s.state]
    : { icon: 'git-pull-request', tone: 'blue' as Tone };
  const live = s.state === 'open' || s.state === 'draft';
  const out: PrGlyphModel = {
    icon: base.icon,
    tone: base.tone,
    checks: null,
    review: null,
    mergeable: null,
    autoMerge: false,
    comments: positive(s.comments),
    reviews: positive(s.reviews),
    lines: [],
  };
  if (live) addLiveLines(out, s);
  const totals: [PrPart, number | null, MessageKey, MessageKey][] = [
    ['comments', out.comments, 'git.review.comments.count.label', 'git.review.pane.comments.label'],
    [
      'reviews',
      out.reviews,
      'space.common.changeRequest.reviews.status',
      'space.ade.pr.row.reviews.label',
    ],
  ];
  for (const [part, count, label, rowLabel] of totals) {
    if (count !== null) {
      out.lines.push({
        part,
        value: String(count),
        label,
        tone: 'neutral',
        vars: { count },
        rowLabel,
        rowValue: String(count),
      });
    }
  }
  return out;
}

/** Checks, review, conflicts and auto-merge of an open or draft request; also sets the tone. */
function addLiveLines(out: PrGlyphModel, s: PrStatus): void {
  const ck = checkKey(s.checksState);
  const g = ck ? CHECK_GLYPH[ck] : null;
  if (ck && g?.dot && g.rollup) {
    out.checks = { key: ck, dot: g.dot, pending: ck === 'pending' || ck === 'expected' };
    out.lines.push({
      part: 'checks',
      value: ck,
      label: g.rollup,
      tone: g.tone,
      rowLabel: 'space.ade.pr.row.checks.label',
      rowValue: t(g.label),
    });
  }
  out.review = reviewKey(s.reviewDecision);
  if (out.review) {
    const r = REVIEW_GLYPH[out.review];
    out.lines.push({
      part: 'review',
      value: out.review,
      label: r.label,
      tone: r.tone,
      rowLabel: 'space.ade.board.branchTag.review.label',
      rowValue: t(r.label),
    });
  }
  if (isMergeable(s.mergeable)) {
    out.mergeable = s.mergeable;
    const m = MERGEABLE_GLYPH[s.mergeable];
    out.lines.push({
      part: 'mergeable',
      value: s.mergeable,
      label: m.label,
      tone: m.tone,
      rowLabel: 'common.merge.label',
      rowValue: t(m.label),
    });
  }
  if (s.autoMerge) {
    out.autoMerge = true;
    out.lines.push({
      part: 'autoMerge',
      value: 'on',
      label: AUTO_MERGE_LABEL,
      tone: 'info',
      rowLabel: 'space.ade.pr.row.autoMerge.label',
      rowValue: t('space.ade.sandbox.rows.on.label'),
    });
  }

  if (out.mergeable === 'conflicting') out.tone = 'red';
  else if (out.review === 'changesRequested') out.tone = 'amber';
  else if (out.autoMerge) out.tone = 'purple';
  else if (out.review === 'approved') out.tone = 'green';
}

/** A total worth a line: positive; zero and unknown are `null`. */
const positive = (n: number | undefined): number | null => (n && n > 0 ? n : null);

/** State and every status line as one sentence, for an accessible name. */
export function prStatusText(s: PrStatus): string {
  return prGlyph(s).lines.reduce(
    (acc, l) => t('common.dotPair.label', { first: acc, second: t(l.label, l.vars) }),
    prStateLabel(s.state),
  );
}
