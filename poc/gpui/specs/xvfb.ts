// A private X display for specs that read pixels: the example runs on it through the driver's
// `direct` host, on lavapipe at scale 2 like `scripts/run-headless.sh`.

import { type ChildProcess, execFileSync, spawn } from 'node:child_process';
import { type App, launch } from './driver';
import { type Image, readImage } from './image';

export const SCALE = 2;

export class Display {
  private constructor(
    private readonly server: ChildProcess,
    readonly name: string,
  ) {}

  static async start(): Promise<Display> {
    const server = spawn('Xvfb', ['-displayfd', '3', '-screen', '0', '2560x1600x24'], {
      stdio: ['ignore', 'ignore', 'ignore', 'pipe'],
    });
    const number = await new Promise<string>((done, reject) => {
      server.stdio[3]?.once('data', (chunk) => done(String(chunk).trim()));
      server.once('error', reject);
      server.once('exit', () => reject(new Error('Xvfb exited')));
    });
    return new Display(server, `:${number}`);
  }

  async launch(
    example: string,
    args: string[] = [],
    env: Record<string, string> = {},
  ): Promise<App> {
    const app = await launch(example, args, {
      KIRA_POC_HOST: 'direct',
      DISPLAY: this.name,
      VK_ICD_FILENAMES: '/usr/share/vulkan/icd.d/lvp_icd.json',
      GPUI_X11_SCALE_FACTOR: String(SCALE),
      ...env,
    });
    if (!app.log.some((l) => /^gpu:.*driver=llvmpipe/.test(l))) {
      await app.close();
      throw new Error(`not on lavapipe\n${app.log.join('\n')}`);
    }
    return app;
  }

  /** The window's pixels, written to `path`. Coordinates are CSS px times `SCALE`. */
  shot(path: string): Image {
    const env = { ...process.env, DISPLAY: this.name };
    execFileSync('import', ['-silent', '-window', 'root', path], { env });
    execFileSync('convert', [path, '-trim', '+repage', path]);
    return readImage(path);
  }

  stop(): void {
    this.server.kill();
  }
}
