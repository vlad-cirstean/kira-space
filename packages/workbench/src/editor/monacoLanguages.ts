import type { EditorLanguageId } from '@shared/domain/editor';

// EditorLanguageId to Monaco language id. `plain` is `plaintext`; `mongo`/`redis` register as
// `kira-*` so an upstream grammar cannot collide.
export function monacoLanguageIdFor(id: EditorLanguageId): string {
  switch (id) {
    case 'json':
      return 'json';
    case 'javascript':
      return 'javascript';
    case 'xml':
      return 'xml';
    case 'sql':
      return 'sql';
    case 'yaml':
      return 'yaml';
    case 'markdown':
      return 'markdown';
    case 'plain':
      return 'plaintext';
    case 'mongo':
      return 'kira-mongo';
    case 'redis':
      return 'kira-redis';
  }
}
