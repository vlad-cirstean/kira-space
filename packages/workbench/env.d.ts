/// <reference types="vite/client" />

// A vite `define`, false in every build; gates the window.__kira* debug hooks.
declare const __KIRA_DEBUG_HOOKS__: boolean;

declare module '*.vue' {
  import type { DefineComponent } from 'vue';

  const component: DefineComponent<Record<string, never>, Record<string, never>, unknown>;
  export default component;
}
