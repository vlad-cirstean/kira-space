import type { TextRef } from '../lib/textRef.ts';
import type { RefRecord } from '../model/ref.ts';
import { isAnnotated } from '../model/tag.ts';
import type { TagCreatePreflight } from './types.ts';

/**
 * A leading `-` and an empty string are rejected for the ordinary reason: git itself would
 * otherwise read either as an option.
 */
export function validateRefName(name: string): {
  readonly valid: boolean;
  readonly error: TextRef | undefined;
} {
  if (name.length === 0) {
    return { valid: false, error: { key: 'git.dialog.refName.empty.error' } };
  }
  if (name.startsWith('-')) {
    return { valid: false, error: { key: 'git.dialog.refName.leadingDash.error' } };
  }
  if (name.includes('@{')) {
    return {
      valid: false,
      error: {
        key: 'git.dialog.refName.reflogShorthand.error',
        params: { sequence: '@{' },
      },
    };
  }
  return { valid: true, error: undefined };
}

export function classifyTagCreate(input: {
  readonly name: string;
  /** The existing tag ref of this name, if any. */
  readonly existing: RefRecord | undefined;
  /** Whether this call is proposing to move an existing tag (`-f`). */
  readonly force: boolean;
}): TagCreatePreflight {
  const { valid, error } = validateRefName(input.name);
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

  const exists = input.existing !== undefined;
  const existingIsAnnotated = input.existing !== undefined && isAnnotated(input.existing);
  // Probe P3: `git tag -f <name> <sha>` on an existing ANNOTATED tag silently downgrades it to
  // lightweight unless `-a -m` is re-supplied. Only relevant to the "move it" (force) path.
  const requiresAnnotationToPreserve = exists && existingIsAnnotated;

  const verdict: TagCreatePreflight['verdict'] = !exists
    ? 'clean'
    : input.force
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
