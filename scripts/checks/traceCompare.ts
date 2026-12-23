#!/usr/bin/env bun
/**
 * Compares the backend calls two drivers made, from two `KIRA_UI_TRACE` directories: per test
 * launch and channel, calls made with other arguments, calls missing and calls added, then the
 * calls no mock answered.
 *
 * bun scripts/checks/traceCompare.ts <web dir> <gpui dir>
 */
import { readdirSync } from 'node:fs';
import { join } from 'node:path';
import { readJson } from '../dedup/config';

/** One launch's file; `args` is already in the matcher's canonical form. */
export interface CallTrace {
  calls: { channel: string; args: string }[];
  misses: string[];
}

function byChannel(calls: CallTrace['calls']): Map<string, string[]> {
  const out = new Map<string, string[]>();
  for (const { channel, args } of calls) {
    const list = out.get(channel) ?? [];
    list.push(args);
    out.set(channel, list);
  }
  return out;
}

export function compareTraces(web: CallTrace, other: CallTrace): string[] {
  const out: string[] = [];
  const was = byChannel(web.calls);
  const now = byChannel(other.calls);
  for (const channel of new Set([...was.keys(), ...now.keys()])) {
    const added = [...(now.get(channel) ?? [])];
    const missing = (was.get(channel) ?? []).filter((args) => {
      const at = added.indexOf(args);
      if (at < 0) return true;
      added.splice(at, 1);
      return false;
    });
    // A call with no partner is missing or added; two left over are one call made differently.
    const wrong = Math.min(missing.length, added.length);
    for (let i = 0; i < wrong; i++) out.push(`wrong ${channel}: ${missing[i]} became ${added[i]}`);
    for (const args of missing.slice(wrong)) out.push(`missing ${channel}: ${args}`);
    for (const args of added.slice(wrong)) out.push(`extra ${channel}: ${args}`);
  }
  for (const channel of other.misses) out.push(`no mock ${channel}`);
  return out;
}

function main(webDir: string | undefined, otherDir: string | undefined): number {
  if (!webDir || !otherDir) {
    console.error('usage: traceCompare.ts <web dir> <gpui dir>');
    return 2;
  }
  const web = new Set(readdirSync(webDir));
  const other = new Set(readdirSync(otherDir));
  let found = 0;
  for (const file of [...new Set([...web, ...other])].sort()) {
    const lines =
      web.has(file) && other.has(file)
        ? compareTraces(readJson(join(webDir, file)), readJson(join(otherDir, file)))
        : [`only the ${web.has(file) ? 'web' : 'other'} run has this launch`];
    for (const line of lines) console.log(`${file}: ${line}`);
    found += lines.length;
  }
  console.log(`trace: ${web.size} web launches, ${other.size} other, ${found} differences`);
  return found ? 1 : 0;
}

if (import.meta.main) process.exit(main(process.argv[2], process.argv[3]));
