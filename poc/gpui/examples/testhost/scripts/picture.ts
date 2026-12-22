// One grid state rendered twice: in a window under Xvfb, and by `testhost --shot` with no display.
// Fails when 0.5 % of pixels or more differ by over 8 in any channel.

import { execFileSync } from 'node:child_process';
import { resolve } from 'node:path';
import { channelGap, px, readImage } from '../../../specs/image';

const ROOT = resolve(import.meta.dir, '../../..');
const TARGET = process.env.CARGO_TARGET_DIR ?? '/tmp/gpui-target';
const FIXTURE = `${ROOT}/examples/grid/testdata/spike-grid.json`;
const ARGS = ['--fixture', FIXTURE, '--select', '2,3:5,6'];
const env = {
  ...process.env,
  CARGO_TARGET_DIR: TARGET,
  KIRA_POC_WINDOW: '746x440',
  KIRA_POC_NO_HOVER: '1',
  VK_ICD_FILENAMES: process.env.VK_ICD_FILENAMES ?? '/usr/share/vulkan/icd.d/lvp_icd.json',
};
// Node leaves an undefined value out of the child's environment.
const headlessEnv = { ...env, DISPLAY: undefined, WAYLAND_DISPLAY: undefined };

const windowShot = `${ROOT}/shots/s1-window.png`;
const headlessShot = `${ROOT}/shots/s1-headless.png`;

execFileSync('sh', [`${ROOT}/scripts/run-headless.sh`, 'grid', 's1-window', '--', ...ARGS], {
  env,
  stdio: ['ignore', 'inherit', 'inherit'],
});
execFileSync('cargo', ['build', '--locked', '-p', 'testhost@0.0.0'], {
  cwd: ROOT,
  env,
  stdio: ['ignore', 'ignore', 'inherit'],
});
execFileSync(`${TARGET}/debug/testhost`, ['--shot', headlessShot, 'grid', ...ARGS], {
  env: headlessEnv,
  stdio: ['ignore', 'inherit', 'inherit'],
});

const a = readImage(windowShot);
const b = readImage(headlessShot);
process.stdout.write(`window ${a.w}x${a.h}, headless ${b.w}x${b.h}\n`);
if (a.w !== b.w || a.h !== b.h) {
  process.stderr.write('sizes differ\n');
  process.exit(1);
}
let off = 0;
for (let y = 0; y < a.h; y++) {
  for (let x = 0; x < a.w; x++) {
    if (channelGap(px(a, x, y), px(b, x, y)) > 8) off++;
  }
}
const share = (100 * off) / (a.w * a.h);
process.stdout.write(`pixels over 8: ${off} of ${a.w * a.h} (${share.toFixed(3)} %)\n`);
process.exit(share < 0.5 ? 0 : 1);
