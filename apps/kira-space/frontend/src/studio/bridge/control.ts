// Thin re-export of bridge/index.ts, the composition root joining Studio with apiControl.ts so
// neither imports the other. Keeps `bridge/control` and rpc.ts paths valid.

export { unwrap } from '@workbench/bridge/rpc';
export { control } from './index';
