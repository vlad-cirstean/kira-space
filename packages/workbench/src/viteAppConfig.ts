import { fileURLToPath } from 'node:url';
import tailwindcss from '@tailwindcss/vite';
import vue from '@vitejs/plugin-vue';
import { defineConfig, type UserConfigExport } from 'vite';

interface DefineAppViteConfigOptions {
  /** This app's directory under `apps/`, where wails3's `-b` writes the module's bindings. */
  app: string;
  /** Default dev port when `WAILS_VITE_PORT` is unset. */
  port: number;
  /** The calling vite.config.ts's `import.meta.url`; every alias resolves relative to it. */
  configUrl: string;
}

// Shared vite config: only the dev-server port and bindings app segment vary.
export function defineAppViteConfig({
  app,
  port,
  configUrl,
}: DefineAppViteConfigOptions): UserConfigExport {
  return defineConfig(({ command }) => {
    // `serve` runs docs/PERF.md's scroll protocol; KIRA_DEBUG_HOOKS adds `window.__kira*` hooks to
    // build:dev and build:test.
    const debugHooks = command === 'serve' || process.env.KIRA_DEBUG_HOOKS === '1';
    return {
      base: './',
      plugins: [
        {
          // Bindings import "/wails/runtime.js", served by Wails; `external: true` keeps it literal
          // in dev and build.
          name: 'external-wails-runtime',
          enforce: 'pre',
          resolveId(id) {
            if (id.startsWith('/wails/')) return { id, external: true };
          },
        },
        vue(),
        tailwindcss(),
      ],
      // `wails3 dev` exports WAILS_VITE_PORT; the Taskfile passes the same port on the CLI.
      server: {
        host: '127.0.0.1',
        port: Number(process.env.WAILS_VITE_PORT) || port,
        strictPort: true,
      },
      resolve: {
        alias: {
          // shadcn-vue's component alias; existing source keeps relative imports.
          '@': fileURLToPath(new URL('./src', configUrl)),
          '@shared': fileURLToPath(new URL('../../../packages/shared', configUrl)),
          '@theme': fileURLToPath(new URL('../../../packages/theme/src', configUrl)),
          // Shared workbench tier; its theme and shared imports resolve only through this table.
          '@workbench': fileURLToPath(new URL('../../../packages/workbench/src', configUrl)),
          '@bindings': fileURLToPath(
            new URL(
              `./bindings/github.com/kirathecat/kira-studio/apps/${app}/internal/bridge`,
              configUrl,
            ),
          ),
          '@bindings-internal': fileURLToPath(
            new URL(`./bindings/github.com/kirathecat/kira-studio/apps/${app}/internal`, configUrl),
          ),
        },
      },
      define: {
        __KIRA_DEBUG_HOOKS__: JSON.stringify(debugHooks),
        __VUE_I18N_FULL_INSTALL__: false,
        __VUE_I18N_LEGACY_API__: false,
        __INTLIFY_PROD_DEVTOOLS__: false,
      },
      build: {
        outDir: 'dist',
        emptyOutDir: true,
      },
    };
  });
}
