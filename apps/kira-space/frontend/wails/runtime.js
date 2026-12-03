// Dev-server stand-in for the runtime bundle Wails serves at `/wails/runtime.js`.
//
// Every generated binding, plus src/bridge/{control,port}.ts, imports that literal absolute URL
// (the bindings are generated with `-b`; a packaged app serves `runtimeJSWithPrelude()` there).
// Vite resolves a leading-slash specifier against its root (this directory), so a real file at
// exactly that path is what lets `vite dev` load the app, with the URL Vite rewrites the import to
// unchanged.
//
// Under `wails3 dev` the app's asset server answers /wails/* itself and proxies the rest to Vite,
// so the running app never fetches this file (the UI tests mount Wails' own bundle, see
// tests/ui/support/mockRuntime.ts). This body is the fallback for the dev server opened in a plain
// browser: the npm package, unbundled, at the version go.mod pins. The production build never
// reaches it: vite.config.ts marks /wails/* external.
export {
  Android,
  Application,
  Browser,
  Call,
  CancelError,
  CancellablePromise,
  CancelledRejectionError,
  Clipboard,
  Create,
  clientId,
  Dialogs,
  Events,
  Flags,
  getTransport,
  IOS,
  JSONStream,
  loadOptionalScript,
  objectNames,
  Screens,
  Stream,
  System,
  setTransport,
  Updater,
  WailsSocket,
  Window,
  WML,
} from '@wailsio/runtime';
