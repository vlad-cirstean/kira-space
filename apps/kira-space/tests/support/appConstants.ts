/** The app values UI specs read. Specs name no `frontend/src` path, so one file changes when the
 * web frontend moves. `defaultSettings` is for the modules the phone build does not bundle; the
 * constants below are copies, held to their Rust twins by `go-ts-vocabulary-parity.spec.ts`. */
import type { TabScope } from '@shared/domain/tabs';

export { defaultSettings } from '../../frontend/src/state/settingsDomain';

/** Twin of `DRAWN_CHARS` (`kira-grid`): the characters a cell draws. */
export const CELL_DISPLAY_CHARS = 2_000;

/** Twin of `REFRESH_COALESCE` (`kira-git-state`), on top of the server's 200ms debounce. */
export const AUTO_REFRESH_COALESCE_MS = 250;

/** Twin of `SPACE_KINDS` (`kira-core`). */
export const SPACE_RENDERABLE_TAB_KINDS = [
  'repo-graph',
  'repo-file',
  'local-file',
  'repo-diff',
  'repo-multi-diff',
  'terminal',
  'script-run',
] as const;

/** Twin of the `KIND` and `module()` pairs of `kira-data` and `kira-api`. */
export const STUDIO_TAB_KIND_MODE = {
  data: 'studio',
  definition: 'studio',
  console: 'studio',
  document: 'studio',
  keyvalue: 'studio',
  stream: 'studio',
  browse: 'studio',
  'http-request': 'api',
  'grpc-request': 'api',
  'environments-editor': 'api',
} as const satisfies Record<string, TabScope>;
export type StudioTabKind = keyof typeof STUDIO_TAB_KIND_MODE;
