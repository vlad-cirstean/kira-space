/** Pure half of `TagDialog.vue`. No `preflight.tagCreate` wire entry exists, so this adapts `core`'s
 *  `classifyTagCreate` over the wire's `RefRow` (it carries `annotation` directly). `validateRefName` is imported
 *  from `core`. */
import { type TextRef, validateRefName } from '@kira/git-core';
import type { RefRow } from '@kira/git-ipc';

type TagCreateVerdict = 'clean' | 'blockedByExisting' | 'movesWithForce' | 'invalidName';

export interface TagCreateState {
  readonly nameValid: boolean;
  readonly nameError: TextRef | undefined;
  readonly exists: boolean;
  readonly existingIsAnnotated: boolean;
  /** Probe P3: `git tag -f <name> <sha>` on an existing ANNOTATED tag silently downgrades it to
   *  lightweight unless `-a -m` is re-supplied — true only on the force path over such a tag. */
  readonly requiresAnnotationToPreserve: boolean;
  readonly verdict: TagCreateVerdict;
}

export function classifyTagName(
  name: string,
  existingTags: readonly RefRow[],
  force: boolean,
): TagCreateState {
  const { valid, error } = validateRefName(name);
  if (!valid) {
    return {
      nameValid: false,
      nameError: error,
      exists: false,
      existingIsAnnotated: false,
      requiresAnnotationToPreserve: false,
      verdict: 'invalidName',
    };
  }
  const existing = existingTags.find((tag) => tag.shortName === name);
  const exists = existing !== undefined;
  const existingIsAnnotated = existing?.annotation !== undefined;
  const requiresAnnotationToPreserve = exists && existingIsAnnotated;
  const verdict: TagCreateVerdict = !exists
    ? 'clean'
    : force
      ? 'movesWithForce'
      : 'blockedByExisting';
  return {
    nameValid: true,
    nameError: undefined,
    exists,
    existingIsAnnotated,
    requiresAnnotationToPreserve,
    verdict,
  };
}

/** Whether Create may be pressed; the annotated and force-over-annotated "needs a message" rules are named branches,
 *  not a template `v-if` chain. */
export function canSubmitTagCreate(
  state: TagCreateState,
  annotated: boolean,
  message: string,
): boolean {
  if (!state.nameValid) return false;
  if (state.verdict === 'blockedByExisting') return false;
  if (annotated && message.trim() === '') return false;
  if (state.requiresAnnotationToPreserve && !(annotated && message.trim() !== '')) return false;
  return true;
}
