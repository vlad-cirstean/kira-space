// Pixel reading for the comparison script and the specs. Needs ImageMagick. Runs on Bun and Node.

import { execFileSync } from 'node:child_process';

export interface Image {
  w: number;
  h: number;
  data: Uint8Array;
}

export type Rgb = [number, number, number];

export const readImage = (path: string): Image => {
  const [w, h] = execFileSync('identify', ['-format', '%w %h', path], { encoding: 'utf8' })
    .split(' ')
    .map(Number);
  const data = execFileSync('convert', [path, '-depth', '8', 'rgb:-'], { maxBuffer: 1 << 30 });
  return { w: w as number, h: h as number, data };
};

export const px = (img: Image, x: number, y: number): Rgb => {
  const i = (y * img.w + x) * 3;
  return [img.data[i] as number, img.data[i + 1] as number, img.data[i + 2] as number];
};

export const channelGap = (a: number[], b: number[]): number =>
  Math.max(
    Math.abs((a[0] as number) - (b[0] as number)),
    Math.abs((a[1] as number) - (b[1] as number)),
    Math.abs((a[2] as number) - (b[2] as number)),
  );

export const toHex = (c: number[]): string =>
  `#${c.map((v) => v.toString(16).padStart(2, '0')).join('')}`;
