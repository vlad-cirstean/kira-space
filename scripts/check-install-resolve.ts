// Drives install.sh's resolve_release and download_release against a local fake GitHub
// (verify-packaging S17).
import { createHash } from 'node:crypto';
import { existsSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const ASSET = 'app.dmg';
const INDEX_ASSET = 'kira-space-releases.txt';

const sha = (b: Uint8Array) => createHash('sha256').update(b).digest('hex');
const body = (tag: string) => new TextEncoder().encode(`disk image of ${tag}`);
const row = (tag: string, edit?: { size?: number; digest?: string }) =>
  `${tag} ${ASSET} ${edit?.size ?? body(tag).length} sha256:${edit?.digest ?? sha(body(tag))}`;
const indexOf = (...rows: string[]) => `# kira-release-index 1\n${rows.join('\n')}\n`;

interface Reply {
  status: number;
  headers?: Record<string, string>;
  body?: string;
}
interface Fake {
  index: Reply;
  assetStatus: number;
}

let fake: Fake;

const server = Bun.serve({
  port: 0,
  hostname: '127.0.0.1',
  fetch(req) {
    const path = new URL(req.url).pathname;
    const reply = (r: Reply) =>
      new Response(r.body ?? '', { status: r.status, headers: r.headers });
    if (path === `/o/r/releases/latest/download/${INDEX_ASSET}`) {
      if (fake.index.status !== 200) return reply(fake.index);
      return new Response(null, { status: 302, headers: { Location: '/cdn/index' } });
    }
    if (path === '/cdn/index') return reply(fake.index);
    const dl = new RegExp(`^/o/r/releases/download/(v[0-9.]+)/${ASSET}$`).exec(path);
    if (dl) {
      if (fake.assetStatus !== 200) return new Response('', { status: fake.assetStatus });
      return new Response(null, { status: 302, headers: { Location: `/cdn/${dl[1]}` } });
    }
    const cdn = /^\/cdn\/(v[0-9.]+)$/.exec(path);
    if (cdn?.[1]) return new Response(body(cdn[1]));
    return new Response('', { status: 500 });
  },
});

interface Case {
  name: string;
  index?: Reply;
  assetStatus?: number;
  req?: string;
  wantOk?: boolean;
  wantTag?: string;
  wantErr?: string[];
}

const ok = (b: string): Reply => ({ status: 200, body: b });
const cases: Case[] = [
  {
    name: 'latest from the index, no API',
    index: ok(indexOf(row('v0.3.20'), row('v0.3.22'))),
    wantOk: true,
    wantTag: 'v0.3.22',
  },
  {
    name: '--tag in the index',
    index: ok(indexOf(row('v0.3.20'), row('v0.3.22'))),
    req: 'v0.3.20',
    wantOk: true,
    wantTag: 'v0.3.20',
  },
  {
    name: '--tag absent from the index',
    index: ok(indexOf(row('v0.3.20'), row('v0.3.22'))),
    req: 'v0.3.21',
    wantErr: ['not a published release'],
  },
  {
    name: 'sha256 mismatch',
    index: ok(indexOf(row('v0.3.22', { digest: '0'.repeat(64) }))),
    wantErr: ['sha256'],
  },
  {
    name: 'size mismatch',
    index: ok(indexOf(row('v0.3.22', { size: 5 }))),
    wantErr: ['size'],
  },
  {
    name: 'malformed index',
    index: ok('# kira-release-index 1\nv0.3.22 only-two-fields\n'),
    wantErr: ['malformed'],
  },
  {
    name: 'index 500',
    index: { status: 500 },
    wantErr: ["couldn't reach"],
  },
  {
    name: 'disk image 404',
    index: ok(indexOf(row('v0.3.22'))),
    assetStatus: 404,
    wantErr: ['not a published release'],
  },
  {
    name: 'index 404',
    index: { status: 404 },
    wantErr: ["couldn't reach"],
  },
];

// Values reach the script as env vars, never spliced into its source.
const driver = `
. scripts/install.sh
GH_WEB="http://127.0.0.1:$T_PORT/o/r"
CURL_PROTO="=http"
ASSET="${ASSET}"
INDEX_ASSET="${INDEX_ASSET}"
APP_NAME="Kira Space"
NOTIFY_FD=""
LOG="$T_WORK/install.log"
WORK="$T_WORK"
resolve_release "$T_REQ"
download_release
printf 'TAG=%s\\n' "$TAG"
`;

let failed = 0;
let ran = 0;
for (const c of cases) {
  fake = {
    index: c.index ?? { status: 404 },
    assetStatus: c.assetStatus ?? 200,
  };
  const work = mkdtempSync(join(tmpdir(), 'check-install-resolve-'));
  try {
    const proc = Bun.spawn(['sh', '-c', driver], {
      stdout: 'pipe',
      stderr: 'pipe',
      env: {
        PATH: process.env.PATH ?? '/usr/bin:/bin',
        HOME: work,
        KIRA_INSTALL_SOURCE_ONLY: '1',
        T_PORT: String(server.port),
        T_WORK: work,
        T_REQ: c.req ?? '',
      },
    });
    const [out, err, code] = await Promise.all([
      new Response(proc.stdout).text(),
      new Response(proc.stderr).text(),
      proc.exited,
    ]);
    const problems: string[] = [];
    if (c.wantOk) {
      if (code !== 0) problems.push(`exit ${code}`);
      if (!out.includes(`TAG=${c.wantTag}`))
        problems.push(`want TAG=${c.wantTag}, got ${out.trim()}`);
      if (!existsSync(join(work, 'app.dmg'))) problems.push('no app.dmg downloaded');
    } else {
      if (code !== 1) problems.push(`exit ${code}, want 1`);
      for (const w of c.wantErr ?? []) if (!err.includes(w)) problems.push(`stderr lacks "${w}"`);
    }
    ran++;
    if (problems.length > 0) {
      failed++;
      console.error(`check-install-resolve: "${c.name}": ${problems.join('; ')}\n${err}`);
    }
  } finally {
    rmSync(work, { recursive: true, force: true });
  }
}
server.stop(true);
if (failed > 0) process.exit(1);
console.log(`check-install-resolve: ${ran} cases passed`);
