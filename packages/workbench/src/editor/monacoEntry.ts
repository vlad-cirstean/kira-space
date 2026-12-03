// The sole contact point with `monaco-editor`, reached only through a dynamic `import()` inside
// monaco.ts's lazy initializer, never a static import in the boot bundle. Static re-exports here:
// an inline dynamic namespace import bundles worse (sqlFormatterEntry.ts's measurement).
//
// `edcore.main.js` does not exist in the pinned 0.56.0, whose `exports` map exposes only
// `monaco-editor/*` -> `esm/vs/*.js`. `monaco-editor/features/register.all.js` is upstream's "every
// standard contribution, no language services, no worker" bundle, used wholesale rather than
// hand-picking contributions and risking a missed transitive dependency.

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
  // `worker` is declared in the .d.ts but not bound in the esm .js (editor.api.js's `export` omits
  // it); matched exactly, not adding a value export the runtime lacks.
} from 'monaco-editor/editor/editor.api.js';

import { languages } from 'monaco-editor/editor/editor.api.js';
import 'monaco-editor/features/register.all.js';
import { withDecorators } from './monarch/decorators';

// Upstream's "every basic language" bundle. Each grammar body stays behind its own lazy `loader`;
// this widens which extensions Monaco recognizes instead of falling back to `plaintext`. Its
// `typescript`/`javascript` registrations are re-registered below with a patched tokenizer.
import 'monaco-editor/languages/definitions/register.all.js';

// 0.56.0 ships no `languages/definitions/json`; borrowing JavaScript's Monarch colored every key
// and value identically. `languages/features/json/tokenization.js` is a worker-free
// `TokensProvider` (only the bundled jsonc-parser scanner; no `jsonMode`, `workerManager` or
// `json.worker`, so the one-worker guard below holds) that tells `string.key.json` from
// `string.value.json`.
languages.register({ id: 'json', extensions: ['.json', '.jsonc'], aliases: ['JSON', 'json'] });
languages.registerTokensProviderFactory('json', {
  // `true` tolerates comments: `.jsonc` shares this id and a commented tsconfig.json is ordinary.
  create: async () =>
    (
      await import('monaco-editor/languages/features/json/tokenization.js')
    ).createTokenizationSupport(true),
});

// `typescript.js`/`javascript.js` share one tokenizer object whose rules and `symbols` regex do not
// match `@`: a decorator falls to `defaultToken: "invalid"` and paints red. `withDecorators`
// prepends one rule emitting `annotation` (Java's convention) onto a shallow clone, never the
// shared original. Registered after the `register.all.js` import: `registerFactory` keeps only the
// latest factory per language id. `languages.register()` and language configuration are not
// repeated (`register.all.js` already wired `onLanguageEncountered` to `setLanguageConfiguration`).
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

// `kira-mongo`/`kira-redis`: two Monarch definitions this app owns, transliterated from
// `editor/languages.ts`'s `StreamLanguage`s (`mongoToken`/`redisToken`, kept there for the
// console). No upstream grammar exists for either (`monaco-sql-languages` was declined for SQL
// itself), the "no library for this job" case CLAUDE.md's library-first rule asks to name.
languages.register({ id: 'kira-mongo' });
languages.registerTokensProviderFactory('kira-mongo', {
  create: async () => (await import('./monarch/mongo')).mongoMonarchLanguage,
});

languages.register({ id: 'kira-redis' });
languages.registerTokensProviderFactory('kira-redis', {
  create: async () => (await import('./monarch/redis')).redisMonarchLanguage,
});

// The one worker: backs `IEditorWorkerService` (the diff editor's diff computation), never a
// language service. `vs/language/*` is never imported, so no typescript/json/css/html workers exist.
export { default as EditorWorker } from 'monaco-editor/editor/editor.worker.js?worker';
