#!/usr/bin/env bun
/**
 * Sorts a blank GPUI run's JSON report into what it says about the assertions: tests that passed
 * (their claims are vacuous), tests that failed in `expect` alone, and tests that failed elsewhere,
 * which prove nothing either way.
 *
 * bun scripts/checks/blankReport.ts <report.json>
 */
import { readJson } from '../dedup/config';

interface ReportError {
  message?: string;
}

interface Suite {
  title: string;
  suites?: Suite[];
  specs?: {
    title: string;
    tests: { status: string; results: { errors?: ReportError[] }[] }[];
  }[];
}

export interface BlankReport {
  passed: string[];
  claimed: string[];
  elsewhere: string[];
}

const EXPECT_CALL = /\bexpect\(/;
// biome-ignore lint/suspicious/noControlCharactersInRegex: the reporter colours its messages
const ANSI = /\u001b\[[\d;]*m/g;

export function blankLists(report: { suites: Suite[] }): BlankReport {
  const out: BlankReport = { passed: [], claimed: [], elsewhere: [] };
  const visit = (suite: Suite, path: readonly string[]): void => {
    const at = [...path, suite.title];
    for (const spec of suite.specs ?? []) {
      const name = [...at, spec.title].join(' › ');
      for (const test of spec.tests) {
        if (test.status === 'skipped') continue;
        if (test.status === 'expected') {
          out.passed.push(name);
          continue;
        }
        const errors = test.results.flatMap((result) => result.errors ?? []);
        const inExpect = (e: ReportError) => EXPECT_CALL.test((e.message ?? '').replace(ANSI, ''));
        const list = errors.length > 0 && errors.every(inExpect) ? out.claimed : out.elsewhere;
        list.push(name);
      }
    }
    for (const child of suite.suites ?? []) visit(child, at);
  };
  for (const suite of report.suites) visit(suite, []);
  return out;
}

function main(path: string | undefined): number {
  if (!path) {
    console.error('usage: blankReport.ts <report.json>');
    return 2;
  }
  const lists = blankLists(readJson<{ suites: Suite[] }>(path));
  for (const [title, names] of [
    ['passed, so the claims are vacuous', lists.passed],
    ['failed outside expect', lists.elsewhere],
  ] as const) {
    console.log(`\n${title}: ${names.length}`);
    for (const name of names) console.log(`  ${name}`);
  }
  console.log(`\nfailed in expect: ${lists.claimed.length}`);
  return 0;
}

if (import.meta.main) process.exit(main(process.argv[2]));
