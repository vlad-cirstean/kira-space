import { look } from '@workbench/testing/ui/look';
import {
  controlsTest,
  formsTest,
  listsTest,
  overlayTest,
  panelsTest,
} from '../ui/widgets/fixtures';

// The shared widgets at rest, one page each: compared once here, not again in every screen.
const pages = [
  ['controls', controlsTest],
  ['forms', formsTest],
  ['overlay', overlayTest],
  ['lists', listsTest],
  ['panels', panelsTest],
] as const;

for (const [name, test] of pages) {
  test(`gallery page: ${name}`, async ({ kira }) => {
    await look(kira.window, `gallery-${name}.png`, { picture: false });
  });
}
