/** Compile-time proof, no runtime: Playwright's objects satisfy the surface unwrapped, and the
 * surface has no residue member. */
import type { Locator, Page } from '@playwright/test';
import type { UiLocator, UiPage } from './surface';

type Satisfies<T extends U, U> = T;

export type PageFits = Satisfies<Page, UiPage>;
export type LocatorFits = Satisfies<Locator, UiLocator>;

type Residue = 'evaluate' | 'evaluateAll' | 'route' | 'waitForTimeout' | 'waitForFunction';
export type NoResidue = Satisfies<Extract<keyof UiPage | keyof UiLocator, Residue>, never>;
