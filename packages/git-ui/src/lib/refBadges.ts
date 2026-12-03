/** Not a Vue SFC: a Vue app per badge per row churns while scrolling. Stash comes only from the
 * `stash` decoration kind. */
import type { DecorationRef } from '@kira/git-core';
import type { ChangeRequestRecord } from '@kira/git-ipc';
import { t } from '@theme/i18n';
import { BADGE_ICONS } from '../icons/index.ts';
import { changeRequestBadgeClass, type RefBadgeVariant, refBadgeClass } from './badgeClass.ts';
import { changeRequestStateLabel } from './changeRequestStateLabel.ts';

// Badge text truncates at ~190px; the full name is in the tooltip.
const HEAD_REF_NAME = 'HEAD';
const BADGE_LABEL_CLASS = 'min-w-0 max-w-47.5 truncate';

const MAX_VISIBLE_BADGES = 3;

export interface BadgeSpec {
  readonly icon: string;
  /** Studio `Badge` tone; never a colour value (B4: colours live in the theme layer). */
  readonly variant: RefBadgeVariant;
  readonly text: string;
  readonly isCurrentBranch: boolean;
  /** Set for `branch`/`remoteBranch`/`stash`: the kinds CommitGrid's hit-test and App's ref menu
   * act on. */
  readonly refKind: 'branch' | 'remoteBranch' | 'stash' | undefined;
  readonly refName: string | undefined;
}

/** One function so badge text and the `+N` overflow title agree. Exhaustive over
 * `DecorationRef["kind"]`. */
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
      // `stash@{N}`, as a `StashEntry`'s `index` renders, so a badge says which stash it is.
      return {
        icon: BADGE_ICONS.stash,
        variant: 'default',
        text: `stash@{${ref.index}}`,
        isCurrentBranch: false,
        refKind: 'stash',
        refName: `stash@{${ref.index}}`,
      };
    case 'head':
      // Detached HEAD has no branch decoration, so it gets the local-branch pill with the text
      // "HEAD".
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
  readonly count: number;
  /** Names every decoration on the row, not only the hidden ones. */
  readonly title: string;
}

interface BadgePlan {
  readonly visible: readonly BadgeSpec[];
  readonly overflow: OverflowSpec | null;
}

/** What to render: which badges show and what the overflow badge says. */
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
  // `ring-current`, not a fixed tone: the ring must read as "this badge" and never clash with
  // `text-{tone}`.
  if (spec.isCurrentBranch) classes.push('outline outline-1 -outline-offset-1 outline-current');
  badge.className = refBadgeClass(variant, 'shrink min-w-0', ...classes);
  if (spec.icon === BADGE_ICONS.tag) badge.dataset.testid = 'badge-tag';
  // The full name is in `data-kira-tip`, read by the one `AttributeTooltip` over the grid host. No
  // `aria-label`: the visible label gives the name.
  badge.setAttribute('data-kira-tip', spec.text);

  // Seam for `CommitGrid.vue`'s `handleContextMenu` hit-test; only for `branch`/`remoteBranch`.
  if (spec.refKind !== undefined && spec.refName !== undefined) {
    badge.dataset.refKind = spec.refKind;
    badge.dataset.refName = spec.refName;
  }

  const icon = document.createElement('span');
  icon.className = `codicon shrink-0 codicon-${spec.icon}`;
  icon.dataset.testid = 'badge-icon';
  // Decorative: the label text carries the information.
  icon.setAttribute('aria-hidden', 'true');
  badge.appendChild(icon);

  const label = document.createElement('span');
  label.className = BADGE_LABEL_CLASS;
  label.textContent = spec.text;
  badge.appendChild(label);

  if (spec.isCurrentBranch) {
    // A check glyph, since a 5x5px dot was easy to miss. `role="img"` + `aria-label` keep it in the
    // accessibility tree.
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

// One badge per commit, never per PR; a PR is not a ref decoration, so no `badgeSpecFor`.

const PR_STATE_PRECEDENCE: Readonly<Record<ChangeRequestRecord['state'], number>> = {
  open: 0,
  draft: 1,
  merged: 2,
  closed: 3,
};

/** Precedence `open > draft > merged > closed`, ties by most recent update. `undefined` for an
 * empty list. */
export function pickBestChangeRequest(
  prs: readonly ChangeRequestRecord[],
): ChangeRequestRecord | undefined {
  if (prs.length === 0) return undefined;
  return [...prs].sort((a, b) => {
    const precedence = PR_STATE_PRECEDENCE[a.state] - PR_STATE_PRECEDENCE[b.state];
    return precedence !== 0 ? precedence : b.updatedAt - a.updatedAt || a.number - b.number;
  })[0];
}

/** Graph indicator for a commit's PRs, `null` when unresolved. A `<button>`, never `<a href>`
 * (Wails navigates); state is a border class. */
export function buildChangeRequestBadge(prs: readonly ChangeRequestRecord[]): HTMLElement | null {
  const best = pickBestChangeRequest(prs);
  if (best === undefined) return null;

  const badge = document.createElement('button');
  badge.className = changeRequestBadgeClass(best.state);
  badge.dataset.testid = 'badge-change-request';
  badge.type = 'button';
  // Not a Tab stop inside the roving-tabindex grid; Enter would toggle the detail pane.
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

/** `null` lets `columns.ts` skip an empty `<span>` on tens of thousands of rows. */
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
