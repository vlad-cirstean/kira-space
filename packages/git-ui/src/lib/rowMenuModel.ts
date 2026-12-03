/** Row context menus' pure half: present/absent/disabled-with-reason in one table (`buildRowMenu`/`buildRefMenu`)
 *  instead of template `v-if`s. */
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

/** Per-commit menu: checkout (detached, gated per op kind), create branch/tag here (never gated). Copy sha/message
 *  reuse `clipboardActions.ts`. */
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
    // worktreeAdd is not in GATED_OP_KINDS (git-core/src/model/operation.ts), so plainItem: creating a worktree mid
    // merge/rebase touches neither sequencer state nor the current worktree.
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

/** Review row's read-only menu: copy sha and message, never gated; mutating items hidden, not disabled. Separate from
 *  `buildRowMenu` so no flag table decides what review rows get. */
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

/** `FileTree.vue`'s "Copy path" menu; `goToFileEnabled` adds "Go to file", absent when the caller has no commit sha. */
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

/** Context menu per ref (picker row or graph badge), not its commit. Branch: checkout/rename/delete. Tag:
 *  checkout/delete/push/delete-on-remote (last two only where a remote is known; `knownRemotes` derives from
 *  `remoteBranches` via `remoteNamesFrom`: no `remotes.list` endpoint). */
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
    // tagPush/tagDeleteRemote are OpRequest kinds opTable does not serve (RunOp's write path has no askpass wiring;
    // see commands.ts MutatingEntry); enabled they rejected silently with E_UNKNOWN_METHOD. Disabled with a reason.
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
  // A remote-tracking ref is read-only here (picker handles checkout); rename/delete are local-only. "Review branch
  // changes" is a read, never gated, absent for a tag.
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
  // Git refuses to delete the current branch. Not a gated op kind (the gate covers what an in-progress operation
  // blocks), so it has its own disablement reason.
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

/** Per-stash menu: Apply, Pop, Drop, Branch (gated; `stashDrop` only looks un-gated because `GATED_OP_KINDS` omits
 *  it) and Show (a read). Cross-branch entries read "Apply here (from <origin>)" (`applyMenuLabel`) and omit Pop,
 *  which drops the stash on success. */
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
