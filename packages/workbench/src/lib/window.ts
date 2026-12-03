// Per-window key from `/?window=<key>`, read synchronously at load; absent or unknown is "main"
// (specs have no `location`).
export const windowKey =
  typeof location === 'undefined'
    ? 'main'
    : (new URLSearchParams(location.search).get('window') ?? 'main');
