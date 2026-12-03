import { createPinia } from 'pinia';

// App Pinia instance, exported for unit tests. Not shared with Studio: one `createPinia()` would
// collide store ids in `bun run test:unit`.
export const pinia = createPinia();
