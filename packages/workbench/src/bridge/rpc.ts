// bridge/rpc.ts: the four bound-call primitives every service surface (Studio's in bridge/index.ts,
// the Api module's in apiControl.ts) shares. Split out of control.ts, which composed apiControl.ts
// back in while apiControl.ts imported these from it: a cycle that worked only because every use
// sat inside a method body, and inverted the intended direction. Both halves now depend only on
// this file.

// See bridge/port.ts's identical import for why this needs the directive below: a tsconfig "paths"
// entry for this specifier breaks Bun's mock.module interception.
// biome-ignore lint/suspicious/noTsIgnore: an "unused directive" kind fails where this resolves fine (see comment above)
// @ts-ignore
import { Events } from '/wails/runtime.js';
import { windowKey as windowKeyValue } from '../lib/window';
import { toCodedError } from './codedError';

// Wails delivers a bound method's error as a RuntimeError whose .message is ipcerr.Error's JSON
// encoding and whose .cause is that {code, message} as an object (apps/kira-space/internal/bridge's
// ipcerr package). Unwrapped once here, so consumers read `err.message` for display and `err.code`
// for branching. `details` (ipcerr.Error's optional `json.RawMessage`) is parsed once here too;
// `undefined` when the producer leaves it unset (`omitempty`).
export function unwrap<T>(p: Promise<T>): Promise<T> {
  return p.catch((err: unknown) => {
    throw toCodedError(err);
  });
}

// Exported so apiControl.ts (the module's own 39-method binding surface) can share it
// rather than a second copy — every bound call, both protocols, goes through the same
// on/trust/unwrap/windowKey.
export function on<T>(name: string, cb: (payload: T) => void): () => void {
  return Events.On(name, (ev: { data: T }) => cb(ev.data));
}

// The generated bindings type array-returning methods as `T[] | null` (a Go nil slice marshals to
// `null`), though every backing service builds an explicit empty slice. `r ?? []` at each call site
// keeps plain array return types instead of pushing that generator conservatism onto callers.
//
// The bindings also type every Go enum-like field (ConnectionSummary.kind, TreeNode.kind,
// OpRecord.kind…) as plain `string`, since Go enum-like types carry no literal-union guarantee. The
// Go value is always a valid member (the same trust boundary as the old Electron IPC handlers), so
// `trust` is a deliberate widen-then-narrow, not a bypass of a real check.
export function trust<T>(v: unknown): T {
  return v as T;
}

export const windowKey = windowKeyValue;
