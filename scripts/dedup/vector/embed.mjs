// Embeds texts with BAAI/bge-small-en-v1.5 (CPU).
// Usage: <bun|node> embed.mjs <in.json> <out.json> [cacheDir]
// in.json: string[]. out.json: { dim, vectors: number[][] } (L2-normalised, so dot = cosine).
// Runs from the shared install `~/.cache/kira-dedup/vector`; scripts/dedup/vectors.ts syncs it.
import { readFileSync, writeFileSync } from 'node:fs';
import { env, pipeline } from '@huggingface/transformers';

// Pinned commit of the model repo; vectors are cached per (model, revision).
const MODEL = 'BAAI/bge-small-en-v1.5';
const REVISION = '5c38ec7c405ec4b44b94cc5a9bb96e735b38267a';

const [input, output, cacheDir] = process.argv.slice(2);
if (cacheDir) env.cacheDir = cacheDir;
const texts = JSON.parse(readFileSync(input, 'utf8'));
const extractor = await pipeline('feature-extraction', MODEL, {
  dtype: 'fp32',
  revision: REVISION,
});
const vectors = [];
const BATCH = 64;
for (let i = 0; i < texts.length; i += BATCH) {
  const t = await extractor(texts.slice(i, i + BATCH), { pooling: 'cls', normalize: true });
  const dim = t.dims[1];
  for (let j = 0; j < t.dims[0]; j++)
    vectors.push(Array.from(t.data.slice(j * dim, (j + 1) * dim)));
}
writeFileSync(output, JSON.stringify({ dim: vectors[0]?.length ?? 0, vectors }));
