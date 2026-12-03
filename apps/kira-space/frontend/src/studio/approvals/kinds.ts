import type { ApprovalItem } from '@shared/domain/approvals';
import type { ConnectionKind } from '@shared/domain/connection';
import { connectionKindSchema } from '@shared/domain/connection';
import {
  type DbMcpApprovalPlan,
  dbExemptionPayloadSchema,
  dbQueryPayloadSchema,
  dbResponsePayloadSchema,
  execPayloadSchema,
  execResponsePayloadSchema,
} from '@shared/domain/dbmcp';
import type { KeptUse } from '@shared/domain/kept';
import { proofReviewPayloadSchema } from '@shared/domain/proof';
import { joinSentences, type MessageKey, t } from '@theme/i18n';
import type {
  ApprovalKinds,
  ApprovalRisk,
  ApprovalVerdict,
  ApprovalWherePart,
} from '@workbench/approvals/registry';
import { formatCount, formatDuration } from '@workbench/behaviour/format';
import { type FunctionalComponent, h, markRaw } from 'vue';
import { z } from 'zod';
import EngineIcon from '../theme/EngineIcon.vue';
import DbExemptionBody from './DbExemptionBody.vue';
import DbExemptionDetails from './DbExemptionDetails.vue';
import DbQueryBody from './DbQueryBody.vue';
import DbQueryDetails from './DbQueryDetails.vue';
import DbResponseBody from './DbResponseBody.vue';
import DbResponseDetails from './DbResponseDetails.vue';
import ExecBody from './ExecBody.vue';
import ExecResponseBody from './ExecResponseBody.vue';
import ProofOpenWindow from './ProofOpenWindow.vue';
import ProofReviewBody from './ProofReviewBody.vue';
import ProofReviewDetails from './ProofReviewDetails.vue';
import ReviewResultOption from './ReviewResultOption.vue';
import ScriptRunBody from './ScriptRunBody.vue';
import ScriptRunDetails from './ScriptRunDetails.vue';

const DB_CLASS_LABEL: Record<string, MessageKey> = {
  read: 'studio.project.connectionDialog.mcp.read.label',
  write: 'studio.project.connectionDialog.mcp.write.label',
  ddl: 'studio.project.connectionDialog.mcp.ddl.label',
  unknown: 'studio.dbMcp.approval.target.unclassified.label',
};

const RANK: Record<string, number> = { read: 0, write: 1, ddl: 2 };

type Fact = NonNullable<ApprovalVerdict['facts']>[number];

const READ_ONLY_TOOLTIP: Record<string, MessageKey> = {
  session: 'studio.dbMcp.approval.readOnly.session.hint',
  app: 'studio.dbMcp.approval.readOnly.app.hint',
  none: 'studio.dbMcp.approval.readOnly.none.hint',
};

// Every read runs on the read lane, and a read-only connection never reaches a write prompt (the
// permission check refuses write and ddl first), so a read prompt is read-only by enforcement.
function readOnlyWording(enforcement: string, connReadOnly: boolean): string {
  return joinSentences(
    t(READ_ONLY_TOOLTIP[enforcement] ?? READ_ONLY_TOOLTIP.none),
    connReadOnly && t('studio.dbMcp.approval.readOnly.connection.hint'),
  );
}

function dbVerdict(item: ApprovalItem): ApprovalVerdict {
  const p = (item.kind === 'db.exemption' ? dbExemptionPayloadSchema : dbQueryPayloadSchema).parse(
    item.payload,
  );
  const facts: Fact[] = [];
  facts.push(...keptFacts(p.kept, 'script' in p ? p.script : null, 'db-approval'));
  const cls = item.operation.class;
  if (cls === 'read') {
    const wording = readOnlyWording(p.enforcement, item.target.readOnly);
    // Kira's own check is not the database's, so it earns a badge and the kind badge carries no lock.
    const lock = p.enforcement === 'app' ? {} : { lock: true, tooltip: wording };
    if (p.enforcement === 'app') {
      facts.unshift({
        text: t('studio.dbMcp.approval.fact.checkedByKira.status'),
        tone: 'caution',
        icon: 'shield',
        tooltip: wording,
      });
    }
    if ('explain' in p && p.explain) {
      return {
        label: t('studio.console.explain.label'),
        tone: 'ok',
        hue: 'explain',
        icon: 'graph',
        facts,
        ...lock,
      };
    }
    const label =
      p.mode === 'masked'
        ? t('studio.dbMcp.approval.op.maskedRead.label')
        : t('studio.project.connectionDialog.mcp.read.label');
    return { label, tone: 'ok', hue: 'read', icon: 'eye', facts, ...lock };
  }
  if (cls === 'write') {
    return {
      label: t('studio.project.connectionDialog.mcp.write.label'),
      tone: 'warn',
      hue: 'write',
      icon: 'edit',
      facts,
    };
  }
  if (cls === 'ddl') {
    return {
      label: t('studio.dbMcp.approval.verdict.schemaChange.label'),
      tone: 'error',
      hue: 'schema',
      icon: 'symbol-structure',
      facts,
    };
  }
  return {
    label: t('studio.dbMcp.approval.target.unclassified.label'),
    tone: 'warn',
    icon: 'question',
    facts,
  };
}

// "Lift limit" does not say read, so a read-only exemption keeps a separate green Read-only badge.
function exemptionVerdict(item: ApprovalItem): ApprovalVerdict {
  const v = dbVerdict(item);
  const facts =
    v.lock && v.tooltip
      ? [
          {
            text: t('common.state.readOnly.status'),
            tone: 'ok' as const,
            icon: 'lock',
            tooltip: v.tooltip,
          },
          ...(v.facts ?? []),
        ]
      : v.facts;
  return {
    ...v,
    label: t('studio.dbMcp.approval.op.liftLimit.label'),
    tone: 'warn',
    hue: 'write',
    icon: 'unlock',
    lock: false,
    tooltip: undefined,
    facts,
  };
}

// The held result: one badge naming what produced it. The table and the Send / Withhold buttons
// already say the rest.
function resultVerdict(read: boolean, ranTooltip: MessageKey): ApprovalVerdict {
  return read
    ? {
        label: t('studio.dbMcp.approval.verdict.readResult.label'),
        tone: 'ok',
        hue: 'read',
        icon: 'eye',
      }
    : {
        label: t('studio.dbMcp.approval.verdict.writeResult.label'),
        tone: 'warn',
        hue: 'write',
        icon: 'edit',
        tooltip: t(ranTooltip),
      };
}

const DbTargetIcon: FunctionalComponent<{ item: ApprovalItem }> = (p) =>
  h(EngineIcon, { kind: p.item.target.kind as ConnectionKind, size: 16 });

const MAX_PLAN_ISSUES = 2;

function dbOperation(item: ApprovalItem): string {
  const key = DB_CLASS_LABEL[item.operation.class];
  return key ? t(key) : item.operation.class;
}

const dbLocationSchema = z.object({ host: z.string().default(''), path: z.string().default('') });

// The connection's host (data font), then its database or path as a chip.
function connectionWhere(item: ApprovalItem): ApprovalWherePart[] {
  const kind = connectionKindSchema.safeParse(item.target.kind).data;
  const loc = dbLocationSchema.parse(item.payload);
  const parts: ApprovalWherePart[] = [];
  // The engine icon names a known kind; text only for an unknown one.
  if (!kind && item.target.kind) parts.push({ text: item.target.kind, label: 'kind' });
  if (loc.host) parts.push({ text: loc.host, label: 'host', data: true });
  if (loc.path) parts.push({ text: loc.path, label: 'database', chip: true, data: true });
  return parts;
}

// The plan's estimate over its threshold, then its issues: two tags, the rest as "+N more".
function planRisks(plan: DbMcpApprovalPlan | null, withRows: boolean): ApprovalRisk[] {
  if (!plan) return [];
  const out: ApprovalRisk[] = [];
  if (withRows && plan.estimatedRowsRead !== null && plan.estimatedRowsRead > plan.thresholdRows) {
    out.push({
      text: t('studio.dbMcp.approval.plan.rowsOver.status', {
        rows: formatCount(plan.estimatedRowsRead),
        limit: formatCount(plan.thresholdRows),
      }),
      tone: 'warn',
      testid: 'db-mcp-approval-plan-rows',
    });
  } else if (
    withRows &&
    plan.estimatedRowsRead !== null &&
    plan.issues.some((i) => i.severity === 'warn')
  ) {
    // The estimate frames the warnings; a clean plan shows nothing.
    out.push({
      text: t('studio.dbMcp.approval.plan.rowsUnder.status', {
        rows: formatCount(plan.estimatedRowsRead),
        limit: formatCount(plan.thresholdRows),
      }),
      tone: 'neutral',
      testid: 'db-mcp-approval-plan-rows',
    });
  }
  for (const issue of plan.issues.slice(0, MAX_PLAN_ISSUES)) {
    out.push({
      text: issue.message,
      tone: issue.severity === 'warn' ? 'warn' : 'neutral',
      tooltip: issue.message,
      testid: 'db-mcp-approval-plan-issue',
    });
  }
  const rest = plan.issues.length - MAX_PLAN_ISSUES + plan.issuesOmitted;
  if (rest > 0) {
    out.push({ text: t('common.more.label', { count: rest }), tone: 'warn' });
  }
  return out;
}

function queryRisks(item: ApprovalItem): ApprovalRisk[] {
  const p = dbQueryPayloadSchema.parse(item.payload);
  const out = [...planRisks(p.plan, true), ...keptRisks(p.kept, item.expiresAt, 'db-approval')];
  // The statement looks less powerful than the mode the agent declared.
  if ((RANK[p.detected] ?? Infinity) < (RANK[p.mode] ?? Infinity)) {
    out.push({
      text: t('studio.dbMcp.approval.detected.label', { class: p.detected }),
      tone: 'warn',
      testid: 'db-mcp-approval-declared-higher',
    });
  }
  return out;
}

function exemptionRisks(item: ApprovalItem): ApprovalRisk[] {
  const p = dbExemptionPayloadSchema.parse(item.payload);
  const out: ApprovalRisk[] = p.limits.map((l) => {
    const show = l.unit === 'ms' ? formatDuration : formatCount;
    const text =
      l.limit === 'statement_timeout'
        ? t('studio.dbMcp.approval.risk.timeout.status', {
            measured: show(l.measured),
            max: show(l.max),
          })
        : t('studio.dbMcp.approval.exemption.limitHit.status', {
            measured: show(l.measured),
            max: show(l.max),
          });
    return {
      text,
      tone: 'warn',
      testid: 'db-mcp-exemption-limit',
      attrs: { 'data-limit': l.limit },
    };
  });
  // Each datum once: the plan's estimate only when no expensive_query limit already says it.
  const hasRowsLimit = p.limits.some((l) => l.limit === 'expensive_query');
  return [
    {
      text: t('studio.dbMcp.approval.exemption.reason.status', { reason: p.reason }),
      tone: 'neutral',
      testid: 'db-mcp-exemption-reason',
    },
    ...out,
    ...planRisks(p.plan, !hasRowsLimit),
    ...keptRisks(p.kept, item.expiresAt, 'db-approval'),
  ];
}

// A name the script may save, marked when it is written as secret.<name>.
const mayKeepName = (m: { name: string; secret: boolean }): string =>
  m.secret ? t('studio.kept.risk.secretName.label', { name: m.name }) : m.name;

type MayKeep = { mayKeep: readonly { name: string; secret: boolean }[] } | null | undefined;

// The chips for the kept variables a request uses and the ones its transform script may keep; the testids
// carry the surface's prefix.
function keptFacts(kept: readonly KeptUse[], script: MayKeep, prefix: string): Fact[] {
  const out: Fact[] = [];
  if (kept.length > 0) {
    out.push({
      text: t('studio.kept.chip.uses.status', { names: kept.map((u) => u.name).join(', ') }),
      tone: 'neutral',
      icon: 'symbol-variable',
      testid: `${prefix}-kept`,
      tooltip: kept
        .map((u) => t('studio.kept.risk.source.label', { name: u.name, request: u.source.request }))
        .join('\n'),
    });
  }
  if (script?.mayKeep.length) {
    out.push({
      text: t('studio.kept.chip.keeps.status', {
        names: script.mayKeep.map(mayKeepName).join(', '),
      }),
      tone: 'neutral',
      icon: 'symbol-variable',
      testid: `${prefix}-kept-writes`,
    });
  }
  return out;
}

// The tag for a kept variable that expires before the card does.
function keptRisks(kept: readonly KeptUse[], expiresAt: number, prefix: string): ApprovalRisk[] {
  if (expiresAt > 0 && kept.some((u) => Date.parse(u.expiresAt) < expiresAt)) {
    return [
      {
        text: t('studio.kept.risk.expiring.status'),
        tone: 'warn',
        testid: `${prefix}-kept-expiring`,
      },
    ];
  }
  return [];
}

// The kept variables a curl request reads; a pending one (a value still to type) has no stored row.
const execKept = (p: ReturnType<typeof execPayloadSchema.parse>): KeptUse[] =>
  (p.request?.kept ?? []).filter((u) => !u.pending);

function execRisks(item: ApprovalItem): ApprovalRisk[] {
  return keptRisks(
    execKept(execPayloadSchema.parse(item.payload)),
    item.expiresAt,
    'exec-approval',
  );
}

// Read is green, write amber, destructive red (the delete hue); a command outside the supported subset
// is amber whatever it declared, since Kira cannot classify it.
function execVerdict(item: ApprovalItem): ApprovalVerdict {
  const p = execPayloadSchema.parse(item.payload);
  const facts: Fact[] = keptFacts(execKept(p), null, 'exec-approval');
  if (p.outside) {
    facts.push({
      text: t('studio.dbMcp.approval.exec.outside.label'),
      tone: 'warn',
      icon: 'warning',
      testid: 'exec-approval-outside',
      tooltip: t('studio.dbMcp.approval.exec.outside.hint'),
    });
    facts.push({
      text: t('studio.dbMcp.approval.exec.declared.status', { effect: p.declared }),
      tone: 'neutral',
      icon: 'info',
      testid: 'exec-approval-declared',
    });
  }
  for (const f of p.facts) {
    facts.push({ text: f.text, tone: 'neutral', icon: 'info', testid: 'exec-approval-fact' });
  }
  if (p.effect === 'read' && !p.outside) {
    return {
      label: t('studio.project.connectionDialog.mcp.read.label'),
      tone: 'ok',
      hue: 'read',
      icon: 'eye',
      facts,
    };
  }
  if (p.effect === 'destructive') {
    return {
      label: t('studio.dbMcp.approval.exec.destructive.label'),
      tone: 'error',
      hue: 'delete',
      icon: 'trash',
      facts,
    };
  }
  return {
    label: t('studio.project.connectionDialog.mcp.write.label'),
    tone: 'warn',
    hue: 'write',
    icon: 'edit',
    facts,
  };
}

// The CLI chip (the body names no binary), then the docker endpoint or gh host; the request host for curl. The
// target name in the header already says the context or repository, so a part equal to it is dropped (curl's
// target is its host).
function execWhere(item: ApprovalItem): ApprovalWherePart[] {
  const p = execPayloadSchema.parse(item.payload);
  if (p.request) return notTarget(item, [{ text: p.request.host, label: 'host', data: true }]);
  return execTool(p.stage?.binary, p.server);
}

const notTarget = (item: ApprovalItem, parts: ApprovalWherePart[]): ApprovalWherePart[] =>
  parts.filter((part) => part.text !== item.target.name);

function execTool(binary: string | undefined, server: string): ApprovalWherePart[] {
  const out: ApprovalWherePart[] = [];
  if (binary) out.push({ text: binary, label: 'tool', data: true });
  if (server) out.push({ text: server, label: 'server', data: true });
  return out;
}

// P520: Studio's approval kinds (internal/approvals Kind* constants). Each maps a subject to its
// renderers; the shared surface supplies the chrome.
export function studioApprovalKinds(): ApprovalKinds {
  return {
    'db.query': {
      content: markRaw(DbQueryBody),
      sections: true,
      details: markRaw(DbQueryDetails),
      monaco: true,
      footerAction: markRaw(ReviewResultOption),
      verdict: dbVerdict,
      targetIcon: markRaw(DbTargetIcon),
      operation: (item) => {
        const p = dbQueryPayloadSchema.parse(item.payload);
        if (p.explain) return t('studio.console.explain.label');
        return p.mode === 'masked'
          ? t('studio.dbMcp.approval.op.maskedRead.label')
          : dbOperation(item);
      },
      where: connectionWhere,
      risks: queryRisks,
    },
    'db.exemption': {
      content: markRaw(DbExemptionBody),
      sections: true,
      monaco: true,
      details: markRaw(DbExemptionDetails),
      footerAction: markRaw(ReviewResultOption),
      operation: () => t('studio.dbMcp.approval.op.liftLimit.label'),
      verdict: exemptionVerdict,
      targetIcon: markRaw(DbTargetIcon),
      where: connectionWhere,
      risks: exemptionRisks,
      labels: () => ({
        approve: t('studio.dbMcp.approval.exemption.approve.label'),
        deny: t('studio.dbMcp.approval.exemption.deny.label'),
      }),
    },
    'db.response': {
      content: markRaw(DbResponseBody),
      sections: true,
      monaco: true,
      details: markRaw(DbResponseDetails),
      operation: () => t('common.field.result.label'),
      verdict: (item) => {
        const p = dbResponsePayloadSchema.parse(item.payload);
        return resultVerdict(
          !p.alreadyRan && (p.mode === undefined || p.mode === 'read' || p.mode === 'masked'),
          'studio.dbMcp.approval.verdict.dbWriteResult.hint',
        );
      },
      targetIcon: markRaw(DbTargetIcon),
      where: connectionWhere,
      labels: () => ({
        approve: t('studio.dbMcp.preview.send.label'),
        deny: t('studio.dbMcp.preview.withhold.label'),
      }),
    },
    'exec.run': {
      content: markRaw(ExecBody),
      sections: true,
      monaco: true,
      verdict: execVerdict,
      risks: execRisks,
      operation: () => t('common.field.command.label'),
      where: execWhere,
      targetData: true,
      footerAction: markRaw(ReviewResultOption),
      requiredInputs: (item) =>
        (execPayloadSchema.parse(item.payload).request?.inputs ?? [])
          .filter((i) => i.state === 'needed')
          .map((i) => ({ name: i.name, label: i.name })),
    },
    'exec.response': {
      content: markRaw(ExecResponseBody),
      sections: true,
      monaco: true,
      operation: () => t('common.field.result.label'),
      verdict: (item) =>
        resultVerdict(
          execResponsePayloadSchema.parse(item.payload).effect === 'read',
          'studio.dbMcp.approval.verdict.dbWriteResult.hint',
        ),
      where: (item) => {
        const p = execResponsePayloadSchema.parse(item.payload);
        if (p.response) {
          return notTarget(item, [{ text: p.response.host, label: 'host', data: true }]);
        }
        return execTool(p.tool, p.server);
      },
      targetData: true,
      labels: () => ({
        approve: t('studio.dbMcp.preview.send.label'),
        deny: t('studio.dbMcp.preview.withhold.label'),
      }),
    },
    'script.run': {
      content: markRaw(ScriptRunBody),
      details: markRaw(ScriptRunDetails),
      operation: () => t('common.run.untitled.title'),
      where: (item) => [{ text: item.target.location, label: 'folder', data: true }],
    },
    'proof.review': {
      content: markRaw(ProofReviewBody),
      details: markRaw(ProofReviewDetails),
      footerAction: markRaw(ProofOpenWindow),
      operation: () => t('common.action.edit.label'),
      where: (item) => [
        {
          text: t('studio.proof.approval.rev.label', {
            n: proofReviewPayloadSchema.parse(item.payload).revision,
          }),
          label: 'revision',
        },
      ],
      requester: () => '',
      labels: () => ({
        approve: t('studio.proof.change.accept.label'),
        deny: t('studio.proof.change.reject.label'),
      }),
    },
  };
}
