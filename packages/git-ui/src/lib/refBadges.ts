/**
 * Pure DOM builders for the ref badges at the start of the message cell. Not a Vue SFC: a SlickGrid
 * formatter is synchronous, and mounting a component per badge per row would create and tear down a
 * Vue app per badge as rows scroll. Nothing inside a grid row is a Vue component.
 *
 * "Is this row a stash" has one source: `DecorationRef`'s `stash` kind (`store.decorationAt(row)`),
 * never a heuristic over the subject line. The graph-column stash node reads the same decoration.
 *
 * Split in two: `badgeSpecFor`/`planBadges` are pure (unit-tested in `tests/unit/ui/refBadges.spec.ts`);
 * `buildRefBadges` and the `build*Element` helpers touch `document` and, with no jsdom in `bun:test`,
 * are exercised only by Playwright.
 */
import type { DecorationRef } from '@kira/git-core';
import type { ChangeRequestRecord } from '@kira/git-ipc';
import { t } from '@theme/i18n';
import { BADGE_ICONS } from '../icons/index.ts';
import { changeRequestBadgeClass, type RefBadgeVariant, refBadgeClass } from './badgeClass.ts';
import { changeRequestStateLabel } from './changeRequestStateLabel.ts';

// Badge text truncates at ~190px (full name in the tooltip); the icon keeps its size.
/** A Git ref name, not prose. */
const HEAD_REF_NAME = 'HEAD';
const BADGE_LABEL_CLASS = 'min-w-0 max-w-47.5 truncate';

/** A row with more than three badges collapses the overflow into a +N badge. */
const MAX_VISIBLE_BADGES = 3;

export interface BadgeSpec {
  readonly icon: string;
  /** Studio `Badge` tone for this kind; never a colour value (B4: colours live in the theme layer). */
  readonly variant: RefBadgeVariant;
  readonly text: string;
  readonly isCurrentBranch: boolean;
  /** Set only for `branch`/`remoteBranch`, plus `"stash"`: the kinds `CommitGrid.vue`'s ref-badge
   *  hit-test (`[data-ref-kind]`) and `App.vue`'s ref context menu act on. A tag/HEAD badge has no menu.
   *  For a stash, `refName` carries `stash@{N}` rather than a ref name (only the top entry has a ref). */
  readonly refKind: 'branch' | 'remoteBranch' | 'stash' | undefined;
  readonly refName: string | undefined;
}

/** The text used both on the badge itself and in a `+N` overflow badge's title list — one
 *  function so the two never disagree about what a decoration is "called". Exhaustive over
 *  `DecorationRef["kind"]`: a new kind is a compile error here, not a silently-dropped badge. */
export function badgeSpecFor(ref: DecorationRef): BadgeSpec {
  switch (ref.kind) {
    case 'branch':
      return {
        icon: BADGE_ICONS.localBranch,
        variant: 'ok',
        text: ref.name,
        isCurrentBranch: ref.isHead,
        refKind: 'branch',
        refName: ref.name,
      };
    case 'remoteBranch':
      return {
        icon: BADGE_ICONS.remoteBranch,
        variant: 'info',
        text: ref.name,
        isCurrentBranch: false,
        refKind: 'remoteBranch',
        refName: ref.name,
      };
    case 'tag':
      return {
        icon: BADGE_ICONS.tag,
        variant: 'default',
        text: ref.name,
        isCurrentBranch: false,
        refKind: undefined,
        refName: undefined,
      };
    case 'stash':
      // `stash@{N}`, the same text a `StashEntry`'s `index` renders elsewhere, so a badge on a
      // non-`stash@{0}` row says which stash it is.
      return {
        icon: BADGE_ICONS.stash,
        variant: 'default',
        text: `stash@{${ref.index}}`,
        isCurrentBranch: false,
        refKind: 'stash',
        refName: `stash@{${ref.index}}`,
      };
    case 'head':
      // Detached HEAD has no branch decoration to modify, so it gets the local-branch pill and dot
      // with the literal text "HEAD", rather than looking like an ordinary commit.
      return {
        icon: BADGE_ICONS.localBranch,
        variant: 'warn',
        text: HEAD_REF_NAME,
        isCurrentBranch: true,
        refKind: undefined,
        refName: undefined,
      };
  }
}

interface OverflowSpec {
  /** The `N` in "+N" — the *hidden* count, not the row's total decoration count. */
  readonly count: number;
  /** Names every decoration on the row, not just the hidden ones: six decorations render three plus
   *  +3 and the title names all six. */
  readonly title: string;
}

interface BadgePlan {
  readonly visible: readonly BadgeSpec[];
  readonly overflow: OverflowSpec | null;
}

/** The pure "what to render" computation: which badges show, and what the overflow badge (if
 *  any) says — with no DOM touched, so this is what `tests/unit/ui/refBadges.spec.ts` exercises
 *  directly. `buildRefBadges` below is a thin DOM-construction layer over this. */
function planBadges(decorations: readonly DecorationRef[]): BadgePlan {
  const specs = decorations.map(badgeSpecFor);
  const visible = specs.slice(0, MAX_VISIBLE_BADGES);
  const overflow: OverflowSpec | null =
    specs.length > MAX_VISIBLE_BADGES
      ? {
          count: specs.length - MAX_VISIBLE_BADGES,
          title: specs.map((spec) => spec.text).join(', '),
        }
      : null;
  return { visible, overflow };
}

function buildBadgeElement(spec: BadgeSpec): HTMLSpanElement {
  const badge = document.createElement('span');
  const variant = spec.variant;
  const classes: string[] = [];
  // G-UX (item 1): a subtle ring on the current-branch badge itself. `ring-current` (not a fixed
  // tone like `ring-info`): the ring must read as "this badge" however many tones exist
  // (ok/warn today), never a colour of its own that can clash with the badge's own text-{tone}.
  if (spec.isCurrentBranch) classes.push('outline outline-1 -outline-offset-1 outline-current');
  badge.className = refBadgeClass(variant, 'shrink min-w-0', ...classes);
  if (spec.icon === BADGE_ICONS.tag) badge.dataset.testid = 'badge-tag';
  // The full name lives in `data-kira-tip`, read by the one `AttributeTooltip` CommitGrid.vue mounts
  // over its grid host, independent of whether CSS truncation clips this badge. Plain DOM code writes
  // the attribute a `TooltipTrigger` would carry. No `aria-label`: the visible label gives the name.
  badge.setAttribute('data-kira-tip', spec.text);

  // The seam `CommitGrid.vue`'s `handleContextMenu` hit-tests (`closest("[data-ref-kind]")`); present
  // only for `branch`/`remoteBranch` (see `BadgeSpec`).
  if (spec.refKind !== undefined && spec.refName !== undefined) {
    badge.dataset.refKind = spec.refKind;
    badge.dataset.refName = spec.refName;
  }

  const icon = document.createElement('span');
  icon.className = `codicon shrink-0 codicon-${spec.icon}`;
  icon.dataset.testid = 'badge-icon';
  // Decorative: the label text (or the overflow badge's title) carries the information.
  icon.setAttribute('aria-hidden', 'true');
  badge.appendChild(icon);

  const label = document.createElement('span');
  label.className = BADGE_LABEL_CLASS;
  label.textContent = spec.text;
  badge.appendChild(label);

  if (spec.isCurrentBranch) {
    // A check glyph, not a 5x5px dot, which was easy to miss; it reads as "current" without colour.
    // Still `role="img"` + `aria-label` so it reaches the accessibility tree as a non-text signal.
    const check = document.createElement('span');
    check.className = 'codicon codicon-check shrink-0 text-info';
    check.setAttribute('role', 'img');
    check.setAttribute('aria-label', t('git.common.currentBranch.tooltip'));
    badge.appendChild(check);
  }

  return badge;
}

function buildOverflowBadge(overflow: OverflowSpec): HTMLSpanElement {
  const badge = document.createElement('span');
  badge.className = refBadgeClass('default', 'shrink-0');
  badge.setAttribute('data-kira-tip', overflow.title);
  badge.textContent = `+${overflow.count}`;
  return badge;
}

// ---------------------------------------------------------------------------------------
// The per-commit graph indicator: one badge per commit, never one per associated PR. A fifth badge
// kind sharing `buildBadgeElement`'s conventions, but it never goes through `badgeSpecFor`/
// `DecorationRef` since a PR is not a ref decoration.
// ---------------------------------------------------------------------------------------

const PR_STATE_PRECEDENCE: Readonly<Record<ChangeRequestRecord['state'], number>> = {
  open: 0,
  draft: 1,
  merged: 2,
  closed: 3,
};

/** Precedence `open > draft > merged > closed`, ties by most recently updated: which one PR the graph
 *  indicator shows when a commit has several. `undefined` for an empty list, never thrown. */
export function pickBestChangeRequest(
  prs: readonly ChangeRequestRecord[],
): ChangeRequestRecord | undefined {
  if (prs.length === 0) return undefined;
  return [...prs].sort((a, b) => {
    const precedence = PR_STATE_PRECEDENCE[a.state] - PR_STATE_PRECEDENCE[b.state];
    return precedence !== 0 ? precedence : b.updatedAt - a.updatedAt || a.number - b.number;
  })[0];
}

/** Builds the graph indicator's badge for one commit's PR(s), or `null` when there is nothing to show:
 *  every non-resolved-with-a-PR outcome (unresolved, in-flight, `disabled`, `unavailable`, none) is
 *  this `null`, so the caller never branches on which. Never a real `<a href>`: under Wails an anchor
 *  click navigates the app window. A `<button data-change-request-number>` instead, routed through
 *  `CommitGrid.vue`'s `onClick` to `DetailActions.openChangeRequest`. State is a border colour class,
 *  never text (`changeRequestBadgeClass`): width is scarce and the tooltip names it. */
export function buildChangeRequestBadge(prs: readonly ChangeRequestRecord[]): HTMLElement | null {
  const best = pickBestChangeRequest(prs);
  if (best === undefined) return null;

  const badge = document.createElement('button');
  badge.className = changeRequestBadgeClass(best.state);
  badge.dataset.testid = 'badge-change-request';
  badge.type = 'button';
  // Not a Tab stop inside the roving-tabindex grid; Enter on it would toggle the detail pane.
  badge.tabIndex = -1;
  badge.dataset.changeRequestNumber = String(best.number);
  const state = changeRequestStateLabel(best.state);
  badge.setAttribute(
    'data-kira-tip',
    prs.length > 1
      ? [
          best.title,
          state,
          t('git.refBadge.changeRequestMore.tooltip', { count: prs.length - 1 }),
        ].join('\n')
      : `${best.title}\n${state}`,
  );

  const label = document.createElement('span');
  label.className = BADGE_LABEL_CLASS;
  label.textContent = `#${best.number}`;
  badge.appendChild(label);

  return badge;
}

/**
 * Builds the inline badge strip for one row's decorations, or `null` for a row with none, so
 * `columns.ts`'s `messageFormatter` skips the wrapper instead of inserting an empty `<span>` into
 * tens of thousands of ordinary rows.
 */
export function buildRefBadges(decorations: readonly DecorationRef[]): HTMLSpanElement | null {
  if (decorations.length === 0) return null;

  const plan = planBadges(decorations);
  const container = document.createElement('span');
  container.className = 'flex items-center gap-1 min-w-0';

  for (const spec of plan.visible) {
    container.appendChild(buildBadgeElement(spec));
  }
  if (plan.overflow !== null) container.appendChild(buildOverflowBadge(plan.overflow));

  return container;
}
