/** Renders the chapter results file from experiment results; thresholds and decision live here. */
import { existsSync, readFileSync } from 'node:fs';
import { ROOT, readJson } from './config';
import { p808 } from './p808common';
import { spendByExp } from './usage';
import { loadTree } from './validate';

// biome-ignore lint/suspicious/noExplicitAny: untyped JSON written by sibling scripts
type Json = Record<string, any>;
type Status = 'PASS' | 'FAIL' | 'not run';

const opt = (...parts: string[]): Json | null => {
  const path = p808(...parts);
  return existsSync(path) ? (readJson<Json>(path) as Json) : null;
};
const fmt = (n: number): string => n.toLocaleString('en-US');
const M = (n: number): string => `${(n / 1e6).toFixed(2)}M`;
const st = (v: unknown): Status => (v === 'PASS' || v === 'FAIL' ? v : 'not run');
const pct = (n: number): string => n.toFixed(3);

interface Results {
  c: Json | null;
  e: Json | null;
  eRefresh: Json | null;
  f: Json | null;
  d: Json | null;
  b: Json | null;
  a: Json | null;
}

export function eStatus(e: Json | null, refresh: Json | null): Status {
  if (!e) return 'not run';
  const det = e.recall >= 1 && e.falseFlagRate <= 0.02 && e.check.edited5Warm.totalMs <= 2000;
  if (!det) return 'FAIL';
  return refresh ? (refresh.refreshFreshPerWeek <= 1.6e6 ? 'PASS' : 'FAIL') : 'not run';
}

/** Section 6, first matching row. */
export function decide(
  s: Record<'a' | 'a3' | 'c' | 'e' | 'f', Status>,
  harmFail: boolean,
): { row: string; outcome: string } {
  if (s.a === 'not run' || s.f === 'not run')
    return { row: 'none', outcome: `undecided: (a) ${s.a}, (f) ${s.f}; section 6 needs both` };
  const guard = harmFail
    ? ' (an (a) harm check FAILED: the map never goes into agent context)'
    : '';
  if (s.a !== 'PASS' && s.c !== 'PASS') return { row: '1', outcome: `NO-GO${guard}` };
  if (s.a === 'PASS' && s.a3 === 'PASS' && s.e === 'PASS' && s.f === 'PASS')
    return { row: '2', outcome: `GO${guard}` };
  if (s.a === 'PASS' && s.a3 !== 'PASS')
    return {
      row: '3a',
      outcome: `LIMITED-GO: no AI map, ship the deterministic stub index with the (d) layer${guard}`,
    };
  if (s.a === 'PASS' && s.e !== 'PASS')
    return {
      row: '3b',
      outcome: `LIMITED-GO: map only for slices whose churn keeps refresh <= 1.6M fresh/week${guard}`,
    };
  if (s.a === 'PASS')
    return {
      row: '3c',
      outcome: `LIMITED-GO: GO for the agent-facing map; fix adjudication in a follow-up phase before any J spend${guard}`,
    };
  if (s.c === 'PASS' && s.f === 'PASS')
    return {
      row: '3d',
      outcome: `LIMITED-GO: one-off lean map for duplicate finding, never committed, never in agent context${guard}`,
    };
  return { row: '3e', outcome: `LIMITED-GO: defer, fix adjudication first${guard}` };
}

function sectionC(c: Json | null): string[] {
  if (!c) return ['## (c) Marginal value: not run', ''];
  const k = (x: string) => `${c.confirmed[x].count} / ${c.confirmed[x].netLoc}`;
  return [
    `## (c) Marginal value: ${c.verdict}`,
    '',
    `- Confirmed clusters, count / netLoc: det-found ${k('det-found')}, map-only ${k('map-only')}, neither ${k('neither')}. All 209: det-found ${c.all['det-found'].count} / ${c.all['det-found'].netLoc}, map-only ${c.all['map-only'].count} / ${c.all['map-only'].netLoc}, neither ${c.all.neither.count} / ${c.all.neither.netLoc}.`,
    `- s_m ${pct(c.sM)} vs threshold ${pct(c.thresholds.sM)} (s_m x 5,506 = ${fmt(Math.round(c.sMTimesELow))} vs ${fmt(c.thresholds.floor)}).`,
    `- Map-only confirmed clusters ${c.mapOnlyConfirmed.length} (threshold ${c.thresholds.clusters}); families ${c.families.length} (${c.families.join(', ')}; threshold ${c.thresholds.families}).`,
    `- Confirm rate: map-sourced ${c.confirmRate.mapSourced.confirmed} / ${c.confirmRate.mapSourced.n} = ${pct(c.confirmRate.mapSourced.rate)}, signal-sourced ${c.confirmRate.signalSourced.confirmed} / ${c.confirmRate.signalSourced.n} = ${pct(c.confirmRate.signalSourced.rate)}.`,
    '',
  ];
}

function sectionE(r: Results): string[] {
  const e = r.e;
  if (!e) return ['## (e) Refresh cost: not run', ''];
  const status = eStatus(e, r.eRefresh);
  const out = [
    `## (e) Refresh cost: ${status === 'not run' ? 'deterministic parts PASS, token part not measured' : status}`,
    '',
    `- Stale per commit over ${e.commits} commits: mean ${e.staleMean.toFixed(2)}, p90 ${e.staleP90}. Totals: changed ${e.total.changed}, added ${e.total.added}, removed ${e.total.removed}, moved ${e.total.moved}.`,
    `- Recall ${e.covered} / ${e.required} = ${e.recall} (threshold 1.00). False-flag rate ${e.falseFlags} / ${e.total.changed} = ${e.falseFlagRate} (threshold <= 0.02).`,
    `- Check, whole repo ${fmt(e.check.files)} files / ${fmt(e.check.units)} units: clean ${e.check.clean.totalMs} ms; 5 edited files warm ${e.check.edited5Warm.totalMs} ms (threshold <= 2000); first run after edits ${e.check.edited5FirstSync.totalMs} ms.`,
    `- Commits per week ${e.commitsPerWeek}; entries per week ${Math.round(e.entriesPerWeek)}.`,
  ];
  if (r.eRefresh)
    out.push(
      `- Tokens per entry: Sonnet ${Math.round(r.eRefresh.sonnet.perEntry)}, Opus ${Math.round(r.eRefresh.opus.perEntry)}. Refresh fresh per week with ${r.eRefresh.model}: ${fmt(Math.round(r.eRefresh.refreshFreshPerWeek))} (threshold <= 1,600,000).`,
    );
  else
    out.push(
      `- Break-even ${Math.round(e.breakEvenTokensPerEntry)} fresh per entry; refresh agents not run, no per-entry measurement.`,
    );
  return [...out, ''];
}

function sectionF(f: Json | null, spot: Json[] | null): string[] {
  if (!f) return ['## (f) Adjudicator precision: not run', ''];
  const list = (spot ?? []).map(
    (s, i) =>
      `${i + 1}. ${s.id} (${s.members.join('; ')}); ledger ${s.ledger.decision} (confidence ${s.ledger.confidence}), labeller ${s.labeller.decision}, refute ${s.refute ?? 'n/a'}. ${s.question}`,
  );
  return [
    `## (f) Adjudicator precision: ${f.verdict}`,
    '',
    `- Sample: ${f.sample.confirmed} confirmed, ${f.sample.notDuplicate} not-duplicate, ${f.sample.keep} keep.`,
    `- Raw agreement ${f.rawAgreement}, kappa ${f.kappa}; ${f.disagreements} disagreements; refute held X ${f.refute.X}, Y ${f.refute.Y}, neither ${f.refute.neither} (ledger upheld ${f.refute.ledgerUpheld}, labeller upheld ${f.refute.labellerUpheld}).`,
    `- Confirmed precision ${f.confirmedPrecision.n} / ${f.confirmedPrecision.of} = ${f.confirmedPrecision.share} (threshold ${f.confirmedPrecision.threshold}).`,
    `- Rejected agreement ${f.rejectedAgreement.n} / ${f.rejectedAgreement.of} = ${f.rejectedAgreement.share} (threshold ${f.rejectedAgreement.threshold}).`,
    '',
    ...(list.length > 0 ? ['Owner spot-check list:', '', ...list, ''] : []),
  ];
}

function sectionD(
  d: Json | null,
  queries: Json | null,
  rejects: Json | null,
  smoke: Json | null,
): string[] {
  if (!d) return ['## (d) Retrieval: not run', ''];
  const row = (arm: string) => {
    const t = d.table[arm];
    if (!t) return `| ${arm} | ${d.notRun?.[arm] ?? 'not run'} |  |  |  |  |  |`;
    const m = (s: string, k: 'file' | 'symbol') =>
      t[s][k] ? `${t[s][k].hit1} / ${t[s][k].hit3} / ${t[s][k].hit10} / ${t[s][k].mrr}` : '-';
    return `| ${arm} | ${m('plain', 'file')} | ${m('plain', 'symbol')} | ${m('ident', 'file')} | ${m('ident', 'symbol')} |`;
  };
  const rej = rejects
    ? `${rejects.rejected.length} rejected, ${rejects.dropped.length} dropped`
    : 'n/a';
  return [
    `## (d) Retrieval: map text helps ${d.mapHelps.pass ? 'PASS' : 'FAIL'}`,
    '',
    `- Queries per style: ${queries?.queries.length ?? d.queries} (plain and ident each); mechanical rejects: ${rej}.`,
    `- Best map arm minus best stub arm (plain, file): ${d.mapHelps.delta ? `dMRR ${d.mapHelps.delta.mrr}, dhit@10 ${d.mapHelps.delta.hit10}` : 'not computable'} (threshold ${d.mapHelps.thresholds.mrr} each).`,
    `- Embedding smoke: ${smoke ? (smoke.ok ? `ok under ${smoke.runtime}` : `not run: ${smoke.error}`) : 'not run'}.`,
    `- Search layer picked: ${d.layer.layer} (${d.layer.why}).`,
    '',
    'hit@1 / hit@3 / hit@10 / MRR:',
    '',
    '| arm | plain file | plain symbol | ident file | ident symbol |',
    '|-----|------------|--------------|------------|--------------|',
    ...Object.keys({ ...d.table, ...d.notRun }).map(row),
    '',
  ];
}

function sectionB(b: Json | null): string[] {
  if (!b) return ['## (b) Mapper model: not run', ''];
  const rows = Object.entries(b.classes as Record<string, Json | null>).map(([cls, m]) =>
    m
      ? `- ${cls}: K ${m.K} (reported), R ${m.R} (>= 0.85), R_core ${m.R_core} (>= 0.90), L ${m.L} (>= 0.75), V ${m.V} (= 1), over-mark ${m.overmark} (<= 1.8), cost ratio ${m.cost} (<= 0.85), ${m.pass ? 'pass' : 'fail'}`
      : `- ${cls}: no data`,
  );
  return [
    `## (b) Mapper model: ${b.verdict}`,
    '',
    ...rows,
    `- D ${b.D.value} = ${b.D.sonnet} / ${b.D.opus} clusters recovered (Sonnet / Opus) of ${b.D.testable} testable (threshold ${b.D.threshold}).`,
    `- Opus-generic confirmed-cluster members Sonnet missed: ${b.missed.length}${b.missed.length > 0 ? ` (${b.missed.map((m: Json) => `${m.member} [${m.sonnet}]`).join('; ')})` : ''}.`,
    '',
  ];
}

function sectionA(a: Json | null, cases: Json | null): string[] {
  const head = cases
    ? [
        `- Cases: ${cases.counts.positive} positive, ${cases.counts.negative} negative, source clusters ${cases.counts['source cluster']}, chapter granularity ${cases.counts['granularity chapter']}; dropped ${cases.dropped.length} candidate(s) (${[...new Set(cases.dropped.map((x: Json) => x.why))].join('; ') || 'none'}).`,
      ]
    : [];
  if (!a) return ['## (a) Replay: not run', '', ...head, ''];
  const h = a.harm;
  return [
    `## (a) Replay: ${a.verdict}`,
    '',
    ...head,
    `- Scored cases: ${a.cases.positive} positive, ${a.cases.negative} negative; excluded for leak: ${a.excludedForLeak.join(', ') || 'none'}.`,
    `- Reuse rate base ${a.reuseRate.base}, map ${a.reuseRate.map}, lift ${a.reuseRate.lift} (>= 0.15); w ${a.discordant.w}, l ${a.discordant.l}, p ${a.discordant.p} (<= 0.10); room: base ${a.reuseRate.base} (<= 0.80).`,
    `- Median fresh base ${fmt(a.median.freshBase)}, map ${fmt(a.median.freshMap)}, ratio ${h.freshRatio} (<= 1.20); median steps base ${a.median.stepsBase}, map ${a.median.stepsMap}, ratio ${h.stepsRatio} (<= 1.20).`,
    `- Wrong reuse base ${a.wrong.base.total} (hallucinated ${a.wrong.base.hallucinated}, unfit ${a.wrong.base.unfit}, decoy ${a.wrong.base.decoyReuse}), map ${a.wrong.map.total} (hallucinated ${a.wrong.map.hallucinated}, unfit ${a.wrong.map.unfit}, decoy ${a.wrong.map.decoyReuse}); delta ${h.wrongDelta} (<= 1); decoy reuse map ${h.decoyMap} of ${h.decoyOf} (<= 1).`,
    `- Find calls (map arm) ${a.findCalls}; unparseable plans ${a.parseFailures}.`,
    '',
    `## (a3) Map vs stub index: ${a.a3 ? a.a3.verdict : 'not run'}`,
    '',
    a.a3
      ? `- Reuse map ${a.a3.reuseRate.map}, stub ${a.a3.reuseRate.stub} (>= 0.10 apart); w ${a.a3.discordant.w}, l ${a.a3.discordant.l}.`
      : '- Not run; counts as not PASS.',
    '',
  ];
}

function spendLines(): string[] {
  const budget = readJson<{ phase: number; caps: Record<string, number> }>(p808('budget.json'));
  const by = spendByExp();
  const lines = Object.entries(budget.caps).map(([exp, cap]) => {
    const v = by.get(exp) ?? { fresh: 0, total: 0 };
    return `- ${exp}: fresh ${M(v.fresh)}, total ${M(v.total)}, cap ${M(cap)}${v.fresh >= cap && cap > 0 ? ' (cap reached)' : ''}`;
  });
  const fresh = [...by.values()].reduce((a, v) => a + v.fresh, 0);
  const total = [...by.values()].reduce((a, v) => a + v.total, 0);
  return [
    ...lines,
    `- Phase: fresh ${M(fresh)}, total ${M(total)}, cap ${M(budget.phase)}${fresh >= budget.phase ? ' (stop rule hit)' : ''}`,
  ];
}

function estimate(r: Results, sonnetOk: boolean | null): string[] {
  const t = loadTree(ROOT);
  const rest = t.manifest.slices.filter((s) => !s.calibration);
  const prod = rest.filter((s) => s.pass === 'prod').length;
  const test = rest.filter((s) => s.pass === 'test').length;
  const opusFresh = prod * 178_000 + test * 322_000;
  const opusTotal = prod * 3_000_000 + test * 4_540_000;
  const lines = [
    `- Remaining slices: ${prod} prod, ${test} test. Opus map: fresh ${M(opusFresh)}, total ${M(opusTotal)} (178k / 322k fresh per slice, P807 round 2).`,
  ];
  if (r.b) {
    const cls = r.b.classes as Record<string, Json | null>;
    const prodFresh = [cls.go, cls.frontend]
      .filter(Boolean)
      .map((m) => (m as Json).sonnetFreshPerSlice);
    const per = {
      prod: prodFresh.reduce((a, x) => a + x, 0) / Math.max(1, prodFresh.length),
      test: cls.test?.sonnetFreshPerSlice ?? 0,
    };
    lines.push(
      `- Sonnet recall-first map: fresh ${M(prod * per.prod + test * per.test)} (${Math.round(per.prod / 1000)}k prod, ${Math.round(per.test / 1000)}k test per slice, measured in (b)).`,
    );
  } else lines.push('- Sonnet map: not measured, (b) not run.');
  lines.push(
    `- Mapper chosen: ${sonnetOk === null ? 'undecided' : sonnetOk ? 'Sonnet recall-first' : 'Opus'}.`,
  );
  lines.push('- K: n/a (cluster agent logs not located in this checkout).');
  const jFull = Math.round((257 * 28137) / 0.0613);
  lines.push(
    `- J: ${M(jFull)} fresh projected (257 per member line x 28,137 / 0.0613 member lines), capped figure 1.15M.`,
  );
  lines.push(
    r.eRefresh
      ? `- Refresh per week: ${M(r.eRefresh.refreshFreshPerWeek)} fresh.`
      : `- Refresh per week: not measured (${r.e ? `${Math.round(r.e.entriesPerWeek)} entries per week, break-even ${Math.round(r.e.breakEvenTokensPerEntry)} fresh per entry` : '(e) not run'}).`,
  );
  lines.push('- Limited rows: scale the map lines to the slices in scope.');
  return lines;
}

export function renderReport(runbook: boolean): string {
  const r: Results = {
    c: opt('c', 'results.json'),
    e: opt('e', 'results.json'),
    eRefresh: opt('e', 'refresh.json'),
    f: opt('f', 'results.json'),
    d: opt('d', 'results.json'),
    b: opt('b', 'results.json'),
    a: opt('a', 'results.json'),
  };
  const status = {
    c: st(r.c?.verdict),
    e: eStatus(r.e, r.eRefresh),
    f: st(r.f?.verdict),
    a: st(r.a?.verdict),
    a3: st(r.a?.a3?.verdict),
  };
  const ran = Object.entries({ ...status, d: r.d ? 'x' : 'not run', b: st(r.b?.verdict) })
    .filter(([, v]) => v !== 'not run')
    .map(([k]) => k);
  const missing = ['c', 'e', 'f', 'd', 'b', 'a', 'a3']
    .filter((k) => !ran.includes(k))
    .map((k) => (k === 'e' && r.e ? 'e (token part)' : k));
  const harmFail = !!r.a && !r.a.checks.harm;
  const dec = decide(status, harmFail);
  const mapper = r.b ? r.b.verdict === 'PASS' : null;
  const spotPath = p808('f', 'spotcheck.json');
  const spot = existsSync(spotPath) ? (readJson<Json[]>(spotPath) as Json[]) : null;
  const setup = existsSync(p808('setup.md')) ? readFileSync(p808('setup.md'), 'utf8').trim() : '';
  const casesJson = opt('a', 'cases.json');
  const a3Skipped = !!r.a && status.a !== 'PASS' && status.a3 === 'not run';
  const open = missing.filter((k) => !(k === 'a3' && a3Skipped));
  const complete = !!r.a && !!r.eRefresh && open.length === 0;
  const statusLine = complete
    ? `Status: complete${a3Skipped ? '; (a3) not run because (a) did not pass' : ''}.`
    : `Status: not complete. Not run: ${open.join(', ')}.`;
  const section = (title: string, file: string): string[] =>
    existsSync(p808(file)) ? [`## ${title}`, '', readFileSync(p808(file), 'utf8').trim(), ''] : [];
  const out = [
    '# P808 results',
    '',
    statusLine,
    '',
    setup,
    '',
    ...sectionC(r.c),
    ...sectionE(r),
    ...sectionF(r.f, spot),
    ...sectionD(
      r.d,
      opt('d', 'queries.json'),
      opt('d', 'rejects.json'),
      opt('d', 'embed-smoke.json'),
    ),
    ...sectionB(r.b),
    ...sectionA(r.a, casesJson),
    '## Decision',
    '',
    `- Matched section 6 row: ${dec.row}. ${dec.outcome}.`,
    `- Mapper model: ${mapper === null ? 'undecided, (b) not run' : mapper ? 'Sonnet recall-first (Opus clusters and adjudicates)' : 'Opus'}.`,
    `- Search layer: ${r.d ? r.d.layer.layer : 'undecided, (d) not run'}.`,
    '',
    '## Token estimate',
    '',
    ...estimate(r, mapper),
    '',
    '## Spend',
    '',
    ...spendLines(),
    '',
    ...section('Deviations', 'deviations.md'),
    ...section('Defaults taken (owner not asked)', 'defaults.md'),
    '## Open questions for the owner',
    '',
    spot
      ? "Spot-check list under (f). Any override of a decision is the owner's call, never of a measured figure."
      : 'Owner spot-check list not produced ((f) not run).',
    '',
  ];
  if (runbook && existsSync(p808('runbook.md')))
    out.push('## Orchestrator runbook', '', readFileSync(p808('runbook.md'), 'utf8').trim(), '');
  return `${out.join('\n')}\n`;
}
