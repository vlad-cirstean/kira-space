import './wailsRuntime';

// Shared globalThis.window stub for tests/unit specs, imported for its side effect: a bare
// `addEventListener`, in case an imported module probes for a DOM global at load.
(globalThis as { window?: unknown }).window = {
  addEventListener: () => {},
};

// bridge/port.ts and control.ts call '/wails/runtime.js' at module scope, so specs reaching either
// need it to resolve under Bun; './wailsRuntime' registers the one shared mock.module.

// Vite `define` replaces __KIRA_DEBUG_HOOKS__ in builds; under Bun the bare identifier must exist.
(globalThis as { __KIRA_DEBUG_HOOKS__?: boolean }).__KIRA_DEBUG_HOOKS__ = false;
