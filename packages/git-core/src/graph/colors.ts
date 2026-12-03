/** The only palette `core` invents: a lane -> integer, never a lane -> hex colour. */
import type { ColorState } from './types.ts';

const DEFAULT_PALETTE_SIZE = 8;

export function initialColorState(paletteSize: number = DEFAULT_PALETTE_SIZE): ColorState {
  return { nextColor: 0, paletteSize };
}

/**
 * Bounded by `paletteSize` iterations, so size 1 or neighbours covering every colour degrade to
 * colour 0 instead of looping.
 */
export function allocateColor(state: ColorState, neighbours: readonly number[]): number {
  const inUse = new Set(neighbours);
  let candidate = state.nextColor % state.paletteSize;
  for (let i = 0; i < state.paletteSize; i++) {
    if (!inUse.has(candidate)) return candidate;
    candidate = (candidate + 1) % state.paletteSize;
  }
  // Every colour is in use by a neighbour (only when paletteSize <= neighbours.size): fall back to
  // the rotating counter's next value rather than loop.
  return state.nextColor % state.paletteSize;
}

/**
 * The state to carry forward after `allocateColor` returns `color`; call sites bump the rotating
 * counter themselves so `allocateColor` stays pure.
 */
export function advanceColorState(state: ColorState, color: number): ColorState {
  return { nextColor: (color + 1) % state.paletteSize, paletteSize: state.paletteSize };
}
