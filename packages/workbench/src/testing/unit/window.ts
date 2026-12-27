// Shared globalThis.window stub for tests/unit, imported for its side effect: a bare
// `addEventListener` for modules probing a DOM global at load.
(globalThis as { window?: unknown }).window = {
  addEventListener: () => {},
};

// Vite `define` replaces __KIRA_DEBUG_HOOKS__ in builds; under Bun the bare identifier must exist.
(globalThis as { __KIRA_DEBUG_HOOKS__?: boolean }).__KIRA_DEBUG_HOOKS__ = false;
