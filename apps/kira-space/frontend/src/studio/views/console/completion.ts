import type { ConnectionKind } from '@shared/domain/connection';
import { MONGO_CONSOLE_METHODS } from '@shared/domain/console';
import {
  decodePath,
  encodePath,
  type PathSegment,
  type RelationColumns,
} from '@shared/domain/tree';
import type { EditorCompletionSource } from '../../editor/completion';
import { rowKey, useTreeStore } from '../../project/state/tree';
import { useMongoFieldSampleStore } from '../shared/mongoFieldSample';
import {
  MONGO_QUERY_OPERATORS,
  MONGO_VALUE_CONSTRUCTORS,
  type MongoValueConstructor,
} from '../shared/mongoVocabulary';
import { sqlDialectFor } from '../shared/sqlIdent';
import { type DdlSchema, EMPTY_DDL_SCHEMA } from './ddl';
import { sqlCompletionSources } from './sqlLanguageService';

// Same {insert, caretOffsetFromEnd} vocabulary as the filter bar; Monaco's snippet placeholder is `$0`.
function toSnippetTemplate(c: MongoValueConstructor): string {
  const pos = c.insert.length - c.caretOffsetFromEnd;
  return `${c.insert.slice(0, pos)}$0${c.insert.slice(pos)}`;
}

// First path segment is the database node's key (`database:<name>`); a console opened from the connection root lacks
// it, so `mongoCollectionNames` degrades to an empty list.
function databaseSegment(path: string): string | null {
  const [first] = path.split('/');
  return first?.startsWith('database:') ? first : null;
}

// Reads the tree's cache: no round trip. Empty (never expanded, or opened from the root) degrades honestly;
// method/operator positions do not depend on it.
function mongoCollectionNames(connectionId: string, path: string): string[] {
  const segment = databaseSegment(path);
  if (!segment) return [];
  const nodes = useTreeStore().children[rowKey(connectionId, segment)] ?? [];
  return nodes.filter((n) => n.kind === 'collection').map((n) => n.name);
}

const RELATION_CONTAINER_KINDS = new Set(['database', 'schema']);

const RELATION_NODE_KINDS = new Set(['table', 'view', 'matview']);

// Same technique for SQL: walks the console path back to the last database:/schema: segment and reads that row's
// children (relation names only, never 'column' nodes). Root consoles use `rootRelationNames`.
export function consoleRelationNames(connectionId: string, path: string): string[] {
  let segments: PathSegment[];
  try {
    segments = decodePath(connectionId, path).segments;
  } catch {
    return [];
  }
  let cut = -1;
  for (let i = segments.length - 1; i >= 0; i--) {
    if (RELATION_CONTAINER_KINDS.has(segments[i]?.kind ?? '')) {
      cut = i;
      break;
    }
  }
  if (cut < 0) return path === '' ? rootRelationNames(connectionId) : [];
  const containerPath = encodePath(segments.slice(0, cut + 1));
  const nodes = useTreeStore().children[rowKey(connectionId, containerPath)] ?? [];
  return nodes.filter((n) => RELATION_NODE_KINDS.has(n.kind)).map((n) => n.name);
}

/** Root has no single container to scope to; the zero-I/O fallback is the deduped union of relation names across
 *  loaded containers. */
function rootRelationNames(connectionId: string): string[] {
  const treeStore = useTreeStore();
  const prefix = rowKey(connectionId, '');
  const names = new Set<string>();
  for (const key of Object.keys(treeStore.children)) {
    if (!key.startsWith(prefix)) continue;
    for (const node of treeStore.children[key] ?? []) {
      if (RELATION_NODE_KINDS.has(node.kind)) names.add(node.name);
    }
  }
  return [...names];
}

// Last db.<collection>.<method>( call before the cursor scopes field-name completion; a heuristic, fine for one
// statement per console.
const DB_METHOD_CALL_RE = /\bdb\.([A-Za-z_$][\w$]*)\.[A-Za-z_$][\w$]*\(/g;

function enclosingCollectionPath(path: string, before: string): string | null {
  const segment = databaseSegment(path);
  if (!segment) return null;
  DB_METHOD_CALL_RE.lastIndex = 0;
  let last: RegExpExecArray | null = null;
  for (let m = DB_METHOD_CALL_RE.exec(before); m; m = DB_METHOD_CALL_RE.exec(before)) last = m;
  if (!last) return null;
  return `${segment}/collection:${encodeURIComponent(last[1] as string)}`;
}

// Four independent contextual positions; offering a rejected method is worse than nothing. A bare identifier inside a
// filter literal offers sampled field names (a sample, not a schema) plus BSON constructors.
function mongoCompletionSource(connectionId: string, path: string): EditorCompletionSource {
  return ({ doc, offset }) => {
    // Not gated on "word non-empty": the `before`-anchored positions (after `db.`) are exactly where the word is
    // empty.
    const wordMatch = /[$\w]*$/.exec(doc.slice(0, offset));
    const wordText = wordMatch ? wordMatch[0] : '';
    const from = offset - wordText.length;
    const before = doc.slice(0, from);

    if (/\bdb\.$/.test(before)) {
      const names = mongoCollectionNames(connectionId, path);
      if (names.length === 0) return null;
      return { from, options: names.map((label) => ({ label, type: 'variable' as const })) };
    }
    if (/\bdb\.[A-Za-z_$][\w$]*\.$/.test(before)) {
      return {
        from,
        options: MONGO_CONSOLE_METHODS.map((label) => ({ label, type: 'method' as const })),
      };
    }
    if (wordText.startsWith('$')) {
      return {
        from,
        options: MONGO_QUERY_OPERATORS.map((label) => ({ label, type: 'keyword' as const })),
      };
    }
    // Six BSON constructors wherever a bare word starts, plus the sampled field names when inside a recognisable
    // call; Monaco narrows the list.
    if (/^[A-Za-z]/.test(wordText)) {
      const collectionPath = enclosingCollectionPath(path, before);
      const fields = collectionPath
        ? useMongoFieldSampleStore().mongoFieldNamesFor(connectionId, collectionPath)
        : [];
      return {
        from,
        options: [
          ...fields.map((label) => ({ label, type: 'property' as const })),
          ...MONGO_VALUE_CONSTRUCTORS.map((c) => ({
            label: c.name,
            snippet: toSnippetTemplate(c),
            type: 'function' as const,
          })),
        ],
      };
    }
    return null;
  };
}

interface RedisCommandInfo {
  name: string;
  hint: string;
}

// The arity hint (`detail`) is what users cannot remember; the command list is curated, not exhaustive.
const REDIS_COMMANDS: readonly RedisCommandInfo[] = [
  { name: 'GET', hint: 'GET key' },
  { name: 'SET', hint: 'SET key value' },
  { name: 'SETEX', hint: 'SETEX key seconds value' },
  { name: 'DEL', hint: 'DEL key [key ...]' },
  { name: 'EXISTS', hint: 'EXISTS key [key ...]' },
  { name: 'EXPIRE', hint: 'EXPIRE key seconds' },
  { name: 'TTL', hint: 'TTL key' },
  { name: 'KEYS', hint: 'KEYS pattern' },
  { name: 'SCAN', hint: 'SCAN cursor [MATCH pattern] [COUNT count]' },
  { name: 'TYPE', hint: 'TYPE key' },
  { name: 'PERSIST', hint: 'PERSIST key' },
  { name: 'RENAME', hint: 'RENAME key newkey' },
  { name: 'INCR', hint: 'INCR key' },
  { name: 'DECR', hint: 'DECR key' },
  { name: 'HGET', hint: 'HGET key field' },
  { name: 'HSET', hint: 'HSET key field value [field value ...]' },
  { name: 'HGETALL', hint: 'HGETALL key' },
  { name: 'HDEL', hint: 'HDEL key field [field ...]' },
  { name: 'LPUSH', hint: 'LPUSH key value [value ...]' },
  { name: 'RPUSH', hint: 'RPUSH key value [value ...]' },
  { name: 'LRANGE', hint: 'LRANGE key start stop' },
  { name: 'SADD', hint: 'SADD key member [member ...]' },
  { name: 'SMEMBERS', hint: 'SMEMBERS key' },
  { name: 'ZADD', hint: 'ZADD key score member [score member ...]' },
  { name: 'ZRANGE', hint: 'ZRANGE key start stop [WITHSCORES]' },
  { name: 'PING', hint: 'PING' },
];

// True only when everything since the statement start (or last `;`) is whitespace; derivable from the text, no parse.
const REDIS_FIRST_TOKEN_RE = /(^|;)\s*$/;

function redisCompletionSource(): EditorCompletionSource {
  return ({ doc, offset, explicit }) => {
    const wordMatch = /[^\s;]*$/.exec(doc.slice(0, offset));
    const wordText = wordMatch ? wordMatch[0] : '';
    const from = offset - wordText.length;
    if (from === offset && !explicit) return null;
    const before = doc.slice(0, from);
    if (!REDIS_FIRST_TOKEN_RE.test(before)) return null;
    return {
      from,
      options: REDIS_COMMANDS.map((cmd) => ({
        label: cmd.name,
        detail: cmd.hint,
        type: 'keyword' as const,
      })),
    };
  };
}

/** SQL kinds: undefined with no DDL document and no cached columns; else the schema+keyword pair. `cached` is the
 *  in-memory metadata cache, never fetched here. */
export function consoleCompletionSources(
  kind: ConnectionKind,
  connectionId: string | null,
  path: string,
  schema?: DdlSchema,
  cached?: readonly RelationColumns[],
): readonly EditorCompletionSource[] | undefined {
  if (kind === 'mongodb' && connectionId) return [mongoCompletionSource(connectionId, path)];
  if (kind === 'redis') return [redisCompletionSource()];
  const dialect = sqlDialectFor(kind);
  if (!dialect) return undefined;
  // Layered: a DDL document wins, but a connection without one still completes table names from the tree cache.
  const relations = connectionId ? consoleRelationNames(connectionId, path) : [];
  return sqlCompletionSources(dialect, schema ?? EMPTY_DDL_SCHEMA, relations, cached ?? []);
}
