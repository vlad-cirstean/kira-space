import './wailsRuntime';

// Shared globalThis.window stub for tests/unit, imported for its side effect: a bare
// `addEventListener` for modules probing a DOM global at load.
(globalThis as { window?: unknown }).window = {
  addEventListener: () => {},
};

// bridge/port.ts and control.ts call '/wails/runtime.js' at module scope; specs reaching either
// need './wailsRuntime' (one shared mock.module).

// Vite `define` replaces __KIRA_DEBUG_HOOKS__ in builds; under Bun the bare identifier must exist.
(globalThis as { __KIRA_DEBUG_HOOKS__?: boolean }).__KIRA_DEBUG_HOOKS__ = false;
