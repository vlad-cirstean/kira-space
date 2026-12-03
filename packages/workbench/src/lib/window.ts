// windowKey identifies this workbench: the shell mints a UUID per window as `/?window=<key>`, read
// synchronously at module load (async Window.Name() cannot guarantee that).
// Absent or unrecognised falls back to "main", for tests/ui, tests/e2e-real and bun tests with no
// `location` global: control.ts imports this at top level, so a hard `location.search` would poison
// every spec importing control.
export const windowKey =
  typeof location === 'undefined'
    ? 'main'
    : (new URLSearchParams(location.search).get('window') ?? 'main');
