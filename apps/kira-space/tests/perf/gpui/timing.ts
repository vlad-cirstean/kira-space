import { readFileSync } from 'node:fs';
import type { UiLocator } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';
import { GpuiSession } from '@workbench/testing/ui/driver/gpui';
import { scroll } from '@workbench/testing/ui/driver/web';
import { percentileNearestRank } from '../../ui/studio/support/measure';

// What the app itself spent on each request, as the host reports it. A spec's own round trips and
// the host's forced draws are not the app's cost.
let spent = 0;
const host = GpuiSession.prototype as unknown as {
  send: (cmd: string, fields?: Record<string, unknown>) => Promise<{ busyMs?: number }>;
};
const send = host.send;
host.send = async function (cmd, fields) {
  const reply = await send.call(this, cmd, fields);
  spent += reply.busyMs ?? 0;
  return reply;
};

/** The app's time over the requests of `run`: dispatch, tasks and the draws they caused. */
export async function timed(run: () => Promise<unknown>): Promise<number> {
  spent = 0;
  await run();
  return spent;
}

export interface Stats {
  p50: number;
  p95: number;
  max: number;
}

/** Prints one `BENCH` line, the load with it, and returns the percentiles to hold. */
export function stats(name: string, values: number[]): Stats {
  const result = {
    p50: percentileNearestRank(values, 50),
    p95: percentileNearestRank(values, 95),
    max: Math.max(...values),
  };
  const load = readFileSync('/proc/loadavg', 'utf8').split(' ')[0];
  console.log(
    `BENCH ${name} n=${values.length} p50=${result.p50.toFixed(1)} p95=${result.p95.toFixed(1)} max=${result.max.toFixed(1)} load1=${load}`,
  );
  return result;
}

/** Wheel steps of 456 px, the fastest of the web ladder, over `list`; checks the list moved. */
export async function wheeled(list: UiLocator, steps = 60): Promise<number[]> {
  const page = list.page();
  const box = await list.boundingBox();
  if (!box) throw new Error('no box to wheel over');
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  const before = await scroll(list).read();
  const times: number[] = [];
  for (let i = 0; i < steps; i++) times.push(await timed(() => page.mouse.wheel(0, 456)));
  expect((await scroll(list).read()).top).toBeGreaterThan(before.top);
  return times;
}

/** A scroll step draws within one 60 Hz frame at the median, and never takes the web's 80 ms. */
export function holdScroll(name: string, times: number[]): void {
  const result = stats(name, times);
  expect.soft(result.p50).toBeLessThanOrEqual(16);
  expect.soft(result.max).toBeLessThanOrEqual(80);
}
