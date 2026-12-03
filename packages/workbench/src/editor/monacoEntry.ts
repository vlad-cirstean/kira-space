// The sole contact point with `monaco-editor`, reached only through a dynamic `import()` inside
// monaco.ts's lazy initializer, never a static import in the boot bundle. Static re-exports here:
// sqlFormatterEntry.ts's measurement showed an inline dynamic namespace import bundles worse.
//
// `edcore.main.js` does not exist in the pinned 0.56.0, which restructured its layout (the `exports`
// map exposes only `monaco-editor/*` -> `esm/vs/*.js`, so a deep `monaco-editor/esm/vs/...` import
// 404s). `monaco-editor/features/register.all.js` is upstream's "every standard contribution, no
// language services, no worker" bundle (the contrib list `editor.main.js` inlines, minus every
// `languages/features/*` and `languages/definitions/*` import), used wholesale rather than hand-picking
// find/hover/folding/bracketMatching/links/wordHighlighter and risking a missed transitive dependency.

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
  // `worker` is declared in this module's own .d.ts but not actually bound in its esm .js (grep
  // confirms editor.api.js's own `export` statement omits it) — matching that mismatch exactly,
  // not adding a value export the runtime module doesn't provide.
} from 'monaco-editor/editor/editor.api.js';

import { languages } from 'monaco-editor/editor/editor.api.js';
import 'monaco-editor/features/register.all.js';
import { withDecorators } from './monarch/decorators';

// Upstream's "every basic language" bundle. Every grammar body stays behind its own lazy `loader`
// inside its `register.js`; this only widens which extensions Monaco recognizes instead of falling
// back to `plaintext`. Its `typescript`/`javascript` registrations are re-registered below with a
// patched tokenizer.
import 'monaco-editor/languages/definitions/register.all.js';

// 0.56.0 ships no `languages/definitions/json` — that grammar was, until now,
// borrowed from JavaScript's Monarch, which has one generic `string` rule and so colors every key
// and value identically. `languages/features/json/tokenization.js` is a real, worker-free
// `TokensProvider` (its only dependency is the bundled jsonc-parser scanner — no `jsonMode`, no
// `workerManager`, no `json.worker`, so the one-worker guard below is untouched) that tells
// `string.key.json` apart from `string.value.json`.
languages.register({ id: 'json', extensions: ['.json', '.jsonc'], aliases: ['JSON', 'json'] });
languages.registerTokensProviderFactory('json', {
  // `true` = tolerate comments: `.jsonc` shares this id, and a commented tsconfig.json is
  // ordinary. Strict JSON is unaffected — the scanner only ever *additionally* recognises them.
  create: async () =>
    (
      await import('monaco-editor/languages/features/json/tokenization.js')
    ).createTokenizationSupport(true),
});

// `typescript.js`/`javascript.js` share one tokenizer object, and neither's rules nor its `symbols`
// regex match `@`: a decorator falls to `defaultToken: "invalid"` and paints red. `withDecorators`
// prepends one rule emitting `annotation` (Java's convention for `@Foo`) onto a shallow clone, never
// the shared original. Registered after the `register.all.js` import: `registerFactory` disposes the
// first factory for a language id and keeps only the latest, so ours must run last. `languages.register()`
// is not repeated (it would duplicate the extension/alias list), nor is language configuration:
// `register.all.js` already wired `onLanguageEncountered` to `setLanguageConfiguration`, a registry
// independent of the tokenizer factory.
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

// `kira-mongo`/`kira-redis` — two Monarch definitions this app owns, a direct
// transliteration of `editor/languages.ts`'s two hand-written `StreamLanguage`s (`mongoToken`/
// `redisToken`, kept there verbatim for the console). No upstream grammar exists for either
// (`monaco-sql-languages` was checked and declined for SQL itself — a fortiori nothing
// covers a Mongo shell or a flat Redis command line), so this is the "no library for this job
// exists" case CLAUDE.md's library-first rule expects to be named, not a shortcut around it.
languages.register({ id: 'kira-mongo' });
languages.registerTokensProviderFactory('kira-mongo', {
  create: async () => (await import('./monarch/mongo')).mongoMonarchLanguage,
});

languages.register({ id: 'kira-redis' });
languages.registerTokensProviderFactory('kira-redis', {
  create: async () => (await import('./monarch/redis')).redisMonarchLanguage,
});

// The one worker: backs `IEditorWorkerService` (the diff editor's diff computation), never a language
// service. `vs/language/*` is never imported here, so the typescript/json/css/html workers never exist.
export { default as EditorWorker } from 'monaco-editor/editor/editor.worker.js?worker';
