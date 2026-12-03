/**
 * The row context menus' pure half. What is present, what is absent, and what is
 * present-but-disabled-with-a-reason is exactly the thing a later phase edits (the exit table
 * grows this same menu), so it lives as one testable table
 * (`buildRowMenu`/`buildRefMenu`) rather than template `v-if` conditionals.
 */
import { canRunOp, describeInProgress } from '@kira/git-core';
import type {
  DecorationRef,
  InProgressOperation,
  OpRequest,
  RefKind,
  StashEntry,
} from '@kira/git-ipc';
import { t } from '@theme/i18n';
import { compareNatural } from '@workbench/behaviour/match';
// MenuItem/MenuSection live in this package's lib/menuModel.ts (a copy of the retired Kui
// context-menu model), re-exported so existing importers of `./rowMenuModel.ts` keep working.
import type { MenuItem, MenuSection } from './menuModel.ts';
import { applyMenuLabel, originLabel } from './stashListModel.ts';
import { renderText } from './text.ts';

export type { MenuSection };

function gatedItem(
  id: string,
  label: string,
  opKind: OpRequest['kind'],
  inProgress: InProgressOperation | null,
  icon?: string,
  danger?: boolean,
): MenuItem {
  const allowed = canRunOp(inProgress, opKind);
  return {
    id,
    label,
    disabled: !allowed,
    disabledReason:
      allowed || inProgress === null ? undefined : renderText(describeInProgress(inProgress)),
    icon,
    danger,
  };
}

function plainItem(id: string, label: string, icon?: string): MenuItem {
  return { id, label, disabled: false, disabledReason: undefined, icon };
}

export interface CommitMenuContext {
  readonly sha: string;
  readonly decorations: readonly DecorationRef[];
  readonly inProgress: InProgressOperation | null;
}

/**
 * The per-commit menu: checkout (detached, gated same as the picker's own checkout — gating is
 * scoped to the op kind, not to where it was invoked from), create branch/tag here (never gated
 * — git does not refuse either mid-op). Copy sha/copy message reuse the
 * `clipboardActions.ts`.
 */
export function buildRowMenu(ctx: CommitMenuContext): MenuSection[] {
  const mutating: MenuItem[] = [
    gatedItem(
      'checkoutDetached',
      t('git.menu.checkoutDetached.label'),
      'checkout',
      ctx.inProgress,
      'check',
    ),
    plainItem('createBranchHere', t('git.menu.newBranch.label'), 'git-branch'),
    plainItem('createTagHere', t('git.menu.newTag.label'), 'tag'),
    // worktreeAdd is not in GATED_OP_KINDS (git-core/src/model/operation.ts) — canRunOp
    // returns true for it unconditionally, so plainItem (not gatedItem, which would gate nothing)
    // is the honest call. Creating a worktree during a merge/rebase touches neither the sequencer
    // state nor the current worktree.
    plainItem('createWorktreeHere', t('git.worktree.create.label'), 'multiple-windows'),
  ];
  return [
    { items: mutating },
    {
      items: [
        plainItem('copySha', t('git.menu.copySha.label'), 'copy'),
        plainItem('copyMessage', t('git.menu.copyCommitMessage.label'), 'copy'),
      ],
    },
  ];
}

/**
 * The read-only per-commit menu of the review view's row: copy sha and copy message only. No
 * checkout/branch/tag/revert, never gated on `canRunOp`, since none are operations git could refuse
 * mid-op; mutating items are hidden rather than disabled. A second, smaller function rather than
 * `buildRowMenu` gated down by a flag, so no table of conditions says what the review row gets.
 */
export function buildReadOnlyRowMenu(): MenuSection[] {
  return [
    {
      items: [
        plainItem('copySha', t('git.menu.copySha.label'), 'copy'),
        plainItem('copyMessage', t('git.menu.copyCommitMessage.label'), 'copy'),
      ],
    },
  ];
}

/**
 * `FileTree.vue`'s right-click "Copy path" menu: one item, the copy-path affordance in every tree.
 * Built directly against `lib/menuModel.ts`'s `MenuItem` like every menu builder in this file.
 * `goToFileEnabled` adds "Go to file": absent (not disabled) for a caller with no commit sha to
 * resolve (`FileTree.vue`'s `sha` prop is optional).
 */
export function buildFileRowMenu(goToFileEnabled: boolean): MenuSection[] {
  const items: MenuItem[] = [];
  if (goToFileEnabled) items.push(plainItem('goToFile', t('common.goToFile.label'), 'go-to-file'));
  items.push(plainItem('copyPath', t('common.action.copyPath.label'), 'copy'));
  return [{ items }];
}

export interface RefMenuContext {
  readonly kind: RefKind;
  readonly shortName: string;
  readonly isHead: boolean;
  /** Set (a remote name) when a tag also exists on that remote: the delete entry's asymmetry warning
   *  (deleting locally does not delete on the remote) is worded by whether that is reachable. */
  readonly knownRemotes: readonly string[];
  readonly inProgress: InProgressOperation | null;
}

/**
 * "every mutating action is available from a context menu on the row it applies to", read
 * literally for a ref: the row a branch/tag operation applies to is the ref itself (the picker's
 * own row, or — once wired — the graph's own ref badge), not the commit it happens to point at.
 * Branch: checkout/rename/delete. Tag: checkout/delete/push/delete-on-remote (the last two only
 * where a remote is known — there is no `remotes.list` endpoint of its own, so
 * `knownRemotes` is derived from the already-loaded `remoteBranches` list rather than a second
 * round trip; see `remoteNamesFrom` below).
 */
export function buildRefMenu(ctx: RefMenuContext): MenuSection[] {
  if (ctx.kind === 'tag') {
    const items: MenuItem[] = [
      gatedItem(
        'checkoutRef',
        t('common.action.checkOut.label'),
        'checkout',
        ctx.inProgress,
        'check',
      ),
      gatedItem(
        'deleteRef',
        t('common.action.delete.label'),
        'tagDelete',
        ctx.inProgress,
        'trash',
        true,
      ),
    ];
    // tagPush/tagDeleteRemote are the two
    // OpRequest kinds opTable has never served (RunOp's write path has no askpass wiring — see
    // commands.ts's own MutatingEntry doc comment for the tracked "move both to remote.run"
    // fix) — these two items were offered enabled anyway, so a click always rejected with
    // E_UNKNOWN_METHOD and the rejection was discarded, a silent no-op with no toast, no error, no
    // announcement. Disabled with a reason until that server-side move lands, rather than
    // offering an action that can never succeed.
    const TAG_REMOTE_OPS_UNSUPPORTED = t('git.menu.notSupported.hint');
    for (const remote of ctx.knownRemotes) {
      items.push({
        id: `pushRef:${remote}`,
        label: t('git.toolbar.push.tooltip', { remote }),
        disabled: true,
        disabledReason: TAG_REMOTE_OPS_UNSUPPORTED,
        icon: 'repo-push',
      });
      items.push({
        id: `deleteRemoteRef:${remote}`,
        label: t('git.menu.deleteOnRemote.label', { remote }),
        disabled: true,
        disabledReason: TAG_REMOTE_OPS_UNSUPPORTED,
        icon: 'trash',
        danger: true,
      });
    }
    return [{ items }];
  }
  // branch or remoteBranch — a remote-tracking ref itself is read-only here (its only action is
  // the checkout the picker's row already offers); rename/delete apply to a local branch only.
  // "Review branch changes" is offered for both — it is a read, never
  // gated on `canRunOp` (the in-progress gate is about operations git would refuse), and is
  // absent for a tag entirely (a tag is a point, not a line of development).
  if (ctx.kind === 'remoteBranch') {
    return [
      {
        items: [
          gatedItem(
            'checkoutRef',
            t('common.action.checkOut.label'),
            'checkout',
            ctx.inProgress,
            'check',
          ),
          plainItem('reviewBranch', t('git.review.start.title'), 'diff-multiple'),
          plainItem('createWorktreeHere', t('git.worktree.create.label'), 'multiple-windows'),
        ],
      },
    ];
  }
  const items: MenuItem[] = [
    gatedItem(
      'checkoutRef',
      t('common.action.checkOut.label'),
      'checkout',
      ctx.inProgress,
      'check',
    ),
    plainItem('renameRef', t('common.action.rename.label'), 'edit'),
    plainItem('reviewBranch', t('git.review.start.title'), 'diff-multiple'),
    plainItem('createWorktreeHere', t('git.worktree.create.label'), 'multiple-windows'),
  ];
  // Git refuses to delete the branch you are currently on — not one of gated op kinds
  // (the gate is scoped to what an in-progress *operation* blocks), so this is its own, simpler
  // disablement with its own reason.
  items.push(
    ctx.isHead
      ? {
          id: 'deleteRef',
          label: t('common.action.delete.label'),
          disabled: true,
          disabledReason: t('git.menu.currentBranch.hint'),
          icon: 'trash',
          danger: true,
        }
      : gatedItem(
          'deleteRef',
          t('common.action.delete.label'),
          'branchDelete',
          ctx.inProgress,
          'trash',
          true,
        ),
  );
  return [{ items }];
}

/**
 * Per-stash menu: Apply, Pop, Drop, Branch (gated on `canRunOp` like every stack-mutating action;
 * `stashDrop` looks un-gated only because `core`'s `GATED_OP_KINDS` never lists it) and Show (a read,
 * never gated). One section: a stash row's sha is already visible via `StashList.vue`/the badge title.
 *
 * Keyed off `entry`/`currentBranch`: the Apply label reads `"Apply here (from <origin>)"` for a
 * cross-branch entry (`applyMenuLabel`), and Pop is OMITTED for one: popping a stash from another
 * branch drops it on success, a trap for "I'll want this back on `main` later". Apply keeps the entry
 * and is the correct verb across a branch boundary.
 */
export function buildStashMenu(
  inProgress: InProgressOperation | null,
  entry: StashEntry,
  currentBranch: string | null | undefined,
): MenuSection[] {
  const crossBranch = originLabel(entry, currentBranch) !== undefined;
  const items: MenuItem[] = [
    gatedItem(
      'stashApply',
      applyMenuLabel(entry, currentBranch),
      'stashApply',
      inProgress,
      'diff-added',
    ),
  ];
  if (!crossBranch) {
    items.push(
      gatedItem(
        'stashPop',
        t('git.dialog.stash.popConfirm.confirm'),
        'stashPop',
        inProgress,
        'export',
      ),
    );
  }
  items.push(
    gatedItem('stashDrop', t('git.menu.stashDrop.label'), 'stashDrop', inProgress, 'trash', true),
    gatedItem(
      'stashBranch',
      t('git.menu.stashBranch.label'),
      'stashBranch',
      inProgress,
      'git-branch',
    ),
    plainItem('stashShow', t('common.action.showChanges.label'), 'eye'),
  );
  return [{ items }];
}

/** Distinct remote names implied by an already-loaded `remoteBranches` list (`origin/main` ->
 *  `origin`); see `buildRefMenu` on why this stands in for a `remotes.list` endpoint. */
export function remoteNamesFrom(remoteBranchNames: readonly string[]): string[] {
  const names = new Set<string>();
  for (const name of remoteBranchNames) {
    const slash = name.indexOf('/');
    if (slash > 0) names.add(name.slice(0, slash));
  }
  return [...names].sort(compareNatural);
}

/** The remote Fetch/Pull/Push target: the current branch's upstream remote when it names a known
 *  remote, else `origin` when present, else the first (alphabetical) name. */
export function defaultRemoteFor(
  knownRemotes: readonly string[],
  upstream: string | undefined,
): string | undefined {
  const fromUpstream = knownRemotes.find((name) => upstream?.startsWith(`${name}/`));
  if (fromUpstream !== undefined) return fromUpstream;
  return knownRemotes.includes('origin') ? 'origin' : knownRemotes[0];
}
