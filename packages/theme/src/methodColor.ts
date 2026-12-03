import type { MethodToken } from '@shared/domain/http';

// Written out in full so Tailwind's scanner finds each literal class (--kira-method-* via
// text-method-*).
const METHOD_TEXT_CLASS: Record<MethodToken, string> = {
  get: 'text-method-get',
  post: 'text-method-post',
  put: 'text-method-put',
  patch: 'text-method-patch',
  delete: 'text-method-delete',
  head: 'text-method-head',
  options: 'text-method-options',
  other: 'text-method-other',
};

export function methodTextClass(token: MethodToken): string {
  return METHOD_TEXT_CLASS[token];
}
