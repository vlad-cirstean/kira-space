import type { MessageKey } from '@theme/i18n';
import { t } from '@theme/i18n';
import type { TextPart } from '@theme/varText';

const MARK = '\u0001';

/** `branchVars` names render as branch chips. */
export function catalogParts(
  key: MessageKey,
  vars: Record<string, string> = {},
  text: Record<string, string | number> = {},
  branchVars: readonly string[] = [],
): TextPart[] {
  const probe = Object.fromEntries(Object.keys(vars).map((n) => [n, `${MARK}${n}${MARK}`]));
  return t(key, { ...text, ...probe })
    .split(MARK)
    .flatMap((seg, i): TextPart[] => {
      if (i % 2 === 1) {
        return [
          branchVars.includes(seg)
            ? { name: seg, value: vars[seg], kind: 'branch' }
            : { name: seg, value: vars[seg] },
        ];
      }
      return seg ? [seg] : [];
    });
}

export function branchParts(
  key: MessageKey,
  vars: Record<string, string> = {},
  text: Record<string, string | number> = {},
): TextPart[] {
  return catalogParts(key, vars, text, Object.keys(vars));
}
