import { shortSha, type TextRef } from '@kira/git-core';
import { t } from '@theme/i18n';

export function renderText(ref: TextRef): string {
  return t(ref.key, ref.params);
}

/** Shown values use `Identifier :short`. */
export function shaLabel(sha: string): string {
  return shortSha(sha);
}
