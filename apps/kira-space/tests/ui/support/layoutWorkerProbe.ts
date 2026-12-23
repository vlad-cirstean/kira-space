import type { UiPage } from '@workbench/testing/ui/driver/api';
import { webPage } from '@workbench/testing/ui/driver/web';

// Test support only; the app has no hook for it.

export interface RaceAction {
  /** Viewport scroll applied before the click, in px (negative scrolls up). */
  readonly scrollBy: number;
}

interface ProbeWindow {
  __kiraLayoutReplies: number;
  __kiraLayoutArmed?: { depth: number; action: RaceAction };
  __kiraRaceSubject?: string | null;
}

export async function installLayoutWorkerProbe(page: UiPage): Promise<void> {
  await webPage(page).evaluate(() => {
    const w = window as unknown as ProbeWindow;
    w.__kiraLayoutReplies = 0;
    const descriptor = Object.getOwnPropertyDescriptor(Worker.prototype, 'onmessage');
    const { get, set } = descriptor ?? {};
    if (!get || !set) throw new Error('Worker.prototype.onmessage is not an accessor');

    const act = (action: RaceAction): void => {
      const viewport = document.querySelector(
        '[data-testid="commit-grid"] .slick-viewport-top.slick-viewport-left',
      );
      if (!viewport) return;
      viewport.scrollTop += action.scrollBy;
      viewport.dispatchEvent(new Event('scroll'));
      const commits = [
        ...document.querySelectorAll<HTMLElement>(
          '[data-testid="commit-grid"] .slick-row[data-row]',
        ),
      ]
        .filter((row) => row.querySelector('[data-testid="message-subject"]'))
        .sort((a, b) => Number(a.dataset.row) - Number(b.dataset.row));
      const target = commits[Math.max(0, commits.length - 2)];
      w.__kiraRaceSubject =
        target?.querySelector('[data-testid="message-subject"]')?.textContent ?? null;
      target?.querySelector<HTMLElement>('.kira-cell-message')?.click();
    };

    Object.defineProperty(Worker.prototype, 'onmessage', {
      configurable: true,
      get() {
        return get.call(this);
      },
      set(handler: unknown) {
        if (typeof handler !== 'function') {
          set.call(this, handler);
          return;
        }
        set.call(this, function wrapped(this: Worker, event: MessageEvent) {
          handler.call(this, event);
          w.__kiraLayoutReplies += 1;
          const armed = w.__kiraLayoutArmed;
          if (!armed) return;
          w.__kiraLayoutArmed = undefined;
          let remaining = armed.depth;
          const step = (): void => {
            if (remaining-- > 0) queueMicrotask(step);
            else act(armed.action);
          };
          step();
        });
      },
    });
  });
}

/** Layout worker replies handled so far. */
export async function layoutReplies(page: UiPage): Promise<number> {
  return webPage(page).evaluate(() => (window as unknown as ProbeWindow).__kiraLayoutReplies ?? 0);
}

/** Runs `action` `depth` microtasks after the next layout reply is handled. */
export async function armAfterLayout(
  page: UiPage,
  depth: number,
  action: RaceAction,
): Promise<void> {
  await webPage(page).evaluate(
    (arg) => {
      const w = window as unknown as ProbeWindow;
      w.__kiraRaceSubject = undefined;
      w.__kiraLayoutArmed = arg;
    },
    { depth, action },
  );
}

export async function raceSubject(page: UiPage): Promise<string | null | undefined> {
  return webPage(page).evaluate(() => (window as unknown as ProbeWindow).__kiraRaceSubject);
}
