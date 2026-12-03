// The Http module's contact with `@faker-js/faker`, reached only through the dynamic `import()` in
// catalog.ts's `loadDynamicGenerator`, never a static import in a module Vite puts in the boot
// bundle. The `/locale/en` subpath makes the single-locale intent explicit (`en`'s data is one
// non-tree-shakeable ~415 KB object; a bare import costs the same).
export { faker } from '@faker-js/faker/locale/en';
