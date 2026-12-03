// Dev-server stand-in for the runtime bundle Wails serves at `/wails/runtime.js`. Every generated binding (bound with `-b`) and src/bridge/{control,port}.ts import that absolute URL;
// Vite resolves a leading-slash specifier against its root, so a real file at exactly that path lets `vite dev` load the app.
// Under `wails3 dev` the asset server answers /wails/* itself, so the running app never fetches this file (UI tests mount Wails' own bundle, see tests/ui/support/mockRuntime.ts).
// It is the fallback for the dev server in a plain browser: the npm package, unbundled, at the version go.mod pins. The production build never reaches it: vite.config.ts marks /wails/* external.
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
