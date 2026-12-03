// Thin re-export of bridge/index.ts, the composition root that joins Studio's surface with apiControl.ts, so neither half imports the other. Keeps every `import { control } from '.../bridge/control'` and rpc.ts primitive path valid.

export { unwrap } from '@workbench/bridge/rpc';
export { control } from './index';
