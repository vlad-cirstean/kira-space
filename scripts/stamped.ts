#!/usr/bin/env bun
/**
 * One command under a stamp, output streamed. For the pre-push and phase-check.sh calls that take
 * a changed-package list and so are no fixed member of `lint-all.ts` or `lint-rules.ts`.
 *
 * bun scripts/stamped.ts <name> [--reads RE | --skips RE] [--installed] [--go] [--rust]
 *   [--history] [--ignored DIR]... [--full] -- '<command>'
 *
 * The command string is part of the digest, so a scoped run and a full run never share a stamp.
 */
import {
  inputsDigest,
  isFresh,
  isFull,
  type Member,
  readInputs,
  runMember,
  settle,
} from './lintStamp';

function parse(argv: string[]): { member: Member; full: boolean } {
  const split = argv.indexOf('--');
  const flags = argv.slice(0, split);
  const cmd = argv.slice(split + 1).join(' ');
  const member: Member = { name: (flags[0] as string).replaceAll('/', '_'), cmd };
  for (let i = 1; i < flags.length; i++) {
    const f = flags[i];
    if (f === '--reads') member.reads = new RegExp(flags[++i] as string);
    else if (f === '--skips') member.skips = new RegExp(flags[++i] as string);
    else if (f === '--ignored') member.ignored = [...(member.ignored ?? []), flags[++i] as string];
    else if (f === '--installed') member.installed = true;
    else if (f === '--go') member.go = true;
    else if (f === '--rust') member.rust = true;
    else if (f === '--history') member.history = true;
  }
  return { member, full: isFull(flags) };
}

async function main(argv: string[]): Promise<number> {
  const { member, full } = parse(argv);
  const own = ['scripts/stamped.ts'];
  let digest = '';
  if (!full) {
    digest = inputsDigest(member, await readInputs([member]), own);
    if (isFresh(member, digest)) {
      console.log(`stamped: ${member.name} skipped, inputs unchanged since its last green run`);
      return 0;
    }
  }
  const r = await runMember(member, full, true);
  if (!full) await settle(r, digest, [member], own, 'stamped');
  return r.status === 'pass' ? 0 : 1;
}

if (import.meta.main) process.exit(await main(process.argv.slice(2)));
