import type { DataGripPreview } from '@shared/domain/datagrip';

export const PROJECT_DIR = '/Users/dev/orders-service';

export const PREVIEW: DataGripPreview = {
  projectDir: PROJECT_DIR,
  rows: [
    {
      uuid: 'uuid-pg',
      name: 'pg-main',
      importable: true,
      kind: 'postgres',
      host: 'pg.example.internal',
      port: 5432,
      database: 'appdb',
      username: 'app',
      passwordOutlook: 'will-attempt',
      warnings: [],
    },
    {
      uuid: 'uuid-oracle',
      name: 'legacy-oracle',
      importable: false,
      skipReason: 'unsupported-engine',
      skipDetail: 'oracle',
      warnings: [],
    },
    {
      uuid: 'uuid-not-saved',
      name: 'ci-db',
      importable: true,
      kind: 'mysql',
      host: 'ci.example.internal',
      port: 3306,
      database: 'ci',
      username: 'ci',
      passwordOutlook: 'not-saved',
      warnings: [],
    },
    {
      uuid: 'uuid-dup',
      name: 'orders-db',
      importable: true,
      kind: 'postgres',
      host: 'db.example.internal',
      port: 5432,
      database: 'orders',
      username: 'app',
      passwordOutlook: 'will-attempt',
      warnings: [],
    },
  ],
};
