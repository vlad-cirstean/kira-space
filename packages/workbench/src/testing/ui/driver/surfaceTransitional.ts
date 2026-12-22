/** The same names as `surface.ts`, as Playwright's own types, so a converted file that still holds
 * residue (`evaluate`, a CSS read) typechecks. `tsconfig.neutral.json` maps `./api` to the strict
 * surface and prints that residue. */
import type { Clock, expect, Keyboard, Locator, Mouse, Page } from '@playwright/test';

export type { UiBox, UiConsoleMessage, UiLocatorFilter, UiSize } from './surface';

export type UiPage = Page;
export type UiLocator = Locator;
export type UiMouse = Mouse;
export type UiKeyboard = Keyboard;
export type UiClock = Clock;
export type UiExpect = typeof expect;
