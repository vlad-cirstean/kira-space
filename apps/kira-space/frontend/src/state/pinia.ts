import { createPinia } from 'pinia';

// The app's one Pinia instance, exported so a unit test can `setActivePinia(pinia)` before touching a store defined outside a component. Byte-identical with Studio's copy but not moved to packages/workbench: a shared `createPinia()` would give both apps' same-named stores (`'tabs'`, `'settings'`, ...) one registry,
// and `bun run test:unit` runs both apps' specs in one process, so their store ids would collide there (each real runtime is a separate bundle). Kept per-app, as in the twin.
export const pinia = createPinia();
