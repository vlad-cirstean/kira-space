// Embeds texts with BAAI/bge-small-en-v1.5 (CPU). Usage: <bun|node> embed.mjs <in.json> <out.json>
// in.json: string[]. out.json: { dim, vectors: number[][] } (L2-normalised, so dot = cosine).
import { readFileSync, writeFileSync } from 'node:fs';
import { pipeline } from '@huggingface/transformers';

const [input, output] = process.argv.slice(2);
const texts = JSON.parse(readFileSync(input, 'utf8'));
const extractor = await pipeline('feature-extraction', 'BAAI/bge-small-en-v1.5', { dtype: 'fp32' });
const vectors = [];
const BATCH = 64;
for (let i = 0; i < texts.length; i += BATCH) {
  const t = await extractor(texts.slice(i, i + BATCH), { pooling: 'cls', normalize: true });
  const dim = t.dims[1];
  for (let j = 0; j < t.dims[0]; j++)
    vectors.push(Array.from(t.data.slice(j * dim, (j + 1) * dim)));
}
writeFileSync(output, JSON.stringify({ dim: vectors[0]?.length ?? 0, vectors }));
