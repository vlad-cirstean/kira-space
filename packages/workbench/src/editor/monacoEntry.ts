// Sole `monaco-editor` contact, reached only via dynamic `import()` in monaco.ts; static re-exports
// bundle better. 0.56.0 has no `edcore.main.js`.

export type {
  CancellationToken,
  Environment,
  IDisposable,
  IEvent,
  IKeyboardEvent,
  IMarkdownString,
  IMouseEvent,
  IPosition,
  IRange,
  IScrollEvent,
  ISelection,
  ITrustedTypePolicy,
  ITrustedTypePolicyOptions,
  MarkdownStringTrustedOptions,
  Thenable,
  UriComponents,
} from 'monaco-editor/editor/editor.api.js';
export {
  CancellationTokenSource,
  Emitter,
  editor,
  KeyCode,
  KeyMod,
  languages,
  MarkerSeverity,
  MarkerTag,
  Position,
  Range,
  Selection,
  SelectionDirection,
  Token,
  Uri,
  // `worker` is in the .d.ts but not bound in the esm .js; matched exactly, no value export the
  // runtime lacks.
} from 'monaco-editor/editor/editor.api.js';

import { languages } from 'monaco-editor/editor/editor.api.js';
import 'monaco-editor/features/register.all.js';
import { withDecorators } from './monarch/decorators';

// Grammar bodies stay lazy; this widens recognized extensions. `typescript`/`javascript` are
// re-registered below with a patched tokenizer.
import 'monaco-editor/languages/definitions/register.all.js';

// 0.56.0 has no json definition; JavaScript's Monarch coloured keys and values alike. The json
// `TokensProvider` is worker-free and tells them apart.
languages.register({ id: 'json', extensions: ['.json', '.jsonc'], aliases: ['JSON', 'json'] });
languages.registerTokensProviderFactory('json', {
  // `true` tolerates comments: `.jsonc` shares this id.
  create: async () =>
    (
      await import('monaco-editor/languages/features/json/tokenization.js')
    ).createTokenizationSupport(true),
});

// The shared tokenizer does not match `@`, so a decorator paints `invalid`; `withDecorators`
// prepends an `annotation` rule on a shallow clone. Registered after `register.all.js`: only the
// latest factory per language id is kept.
languages.registerTokensProviderFactory('typescript', {
  create: async () =>
    withDecorators(
      (await import('monaco-editor/languages/definitions/typescript/typescript.js')).language,
    ),
});
languages.registerTokensProviderFactory('javascript', {
  create: async () =>
    withDecorators(
      (await import('monaco-editor/languages/definitions/javascript/javascript.js')).language,
    ),
});

// Two Monarch definitions this app owns, transliterated from the console's `StreamLanguage`s. No
// upstream grammar exists for either.
languages.register({ id: 'kira-mongo' });
languages.registerTokensProviderFactory('kira-mongo', {
  create: async () => (await import('./monarch/mongo')).mongoMonarchLanguage,
});

languages.register({ id: 'kira-redis' });
languages.registerTokensProviderFactory('kira-redis', {
  create: async () => (await import('./monarch/redis')).redisMonarchLanguage,
});

// Backs the diff editor's diff computation, never a language service; `vs/language/*` is never
// imported, so no other workers exist.
export { default as EditorWorker } from 'monaco-editor/editor/editor.worker.js?worker';
