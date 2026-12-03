// The only contact with `@faker-js/faker`, reached by dynamic `import()` so it stays out of the
// boot bundle; `/locale/en` states single-locale intent.
export { faker } from '@faker-js/faker/locale/en';
