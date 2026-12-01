import type { ConnectionKind } from '@shared/domain/connection';

export const KIND_LABEL: Record<ConnectionKind, string> = {
  postgres: 'PostgreSQL',
  mariadb: 'MariaDB',
  mysql: 'MySQL',
  sqlite: 'SQLite',
  clickhouse: 'ClickHouse',
  mongodb: 'MongoDB',
  redis: 'Redis',
  kafka: 'Kafka',
  sqs: 'SQS',
  s3: 'S3',
};

// Each engine owns a hue distinct from the engines it most often sits beside in the list.
export const KIND_ACCENT_CLASS: Record<ConnectionKind, string> = {
  postgres: 'text-cat-cyan',
  mariadb: 'text-cat-blue',
  mysql: 'text-cat-teal',
  sqlite: 'text-cat-violet',
  clickhouse: 'text-cat-orange',
  mongodb: 'text-cat-green',
  redis: 'text-cat-red',
  kafka: 'text-cat-amber',
  sqs: 'text-cat-magenta',
  s3: 'text-cat-olive',
};

export const SUPPORTED_KINDS: ReadonlySet<ConnectionKind> = new Set([
  'postgres',
  'mariadb',
  'mysql',
  'sqlite',
  'clickhouse',
  'mongodb',
  'redis',
  'kafka',
  'sqs',
  's3',
]);
