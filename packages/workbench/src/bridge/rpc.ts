// Bound-call primitives shared by every service surface. Split from control.ts, whose import cycle
// with apiControl.ts worked only because uses sat inside method bodies.

// See bridge/port.ts's identical import for why this needs the directive below: a tsconfig "paths"
// entry for this specifier breaks Bun's mock.module interception.
// biome-ignore lint/suspicious/noTsIgnore: an "unused directive" kind fails where this resolves fine (see comment above)
// @ts-ignore
import { Events } from '/wails/runtime.js';
import { windowKey as windowKeyValue } from '../lib/window';
import { toCodedError } from './codedError';

// See toCodedError: Wails error JSON is unwrapped once here so consumers read `err.message` and
// `err.code`; `details` is parsed too, `undefined` when unset (`omitempty`).
export function unwrap<T>(p: Promise<T>): Promise<T> {
  return p.catch((err: unknown) => {
    throw toCodedError(err);
  });
}

// Exported so apiControl.ts shares it: every bound call goes through the same
// on/trust/unwrap/windowKey.
export function on<T>(name: string, cb: (payload: T) => void): () => void {
  return Events.On(name, (ev: { data: T }) => cb(ev.data));
}

// Bindings type arrays `T[] | null` (Go nil slice) and enum-like fields as `string`; services
// send empty slices and valid members, so `trust` narrows, bypassing no real check.
export function trust<T>(v: unknown): T {
  return v as T;
}

export const windowKey = windowKeyValue;
